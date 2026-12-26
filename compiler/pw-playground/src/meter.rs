//! **A function that is run here ends, and sooner than its server would end
//! it.** What a page works out is the reader's own code, and it may recurse
//! without end, or for longer than anyone waits. A server gives each run so
//! much fuel, one for an instruction, and so much memory. A browser gives a
//! page neither, and stopping a thread does not stop WebAssembly in every
//! engine (WebKit's runs on). So the compiler's module is written again to
//! count what it does, and it traps where it has done too much.
//!
//! What is counted is never less than the fuel a server would take: each
//! function as it is entered, and each loop at each turn, is charged for
//! all the instructions it holds, those of a branch not taken too, and a
//! copy for its bytes besides. The memory and the table that a module
//! begins with are charged for whole, since an engine fills as much of them
//! as its machine's pages make it. So a page is not drawn here that
//! `pw-dev-server`, which the tutorial runs, would refuse for its fuel or
//! its memory. A page well short of those limits may be refused here alone;
//! and so may one that calls deeper than the browser's own stack, which is
//! less than a server's and not the same in each engine.

use std::convert::Infallible;

use wasm_encoder::reencode::{Error, Reencode, utils};
use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, Function, GlobalSection, GlobalType, Instruction,
    MemoryType, Module, TableType, ValType,
};
use wasmparser::{BinaryReaderError, FunctionBody, GlobalSectionReader, Operator, Parser};

/// The most instructions one function may be charged for: `pw-dev-server`'s
/// fuel for one run (`invocation_limits`).
pub const FUEL: i32 = 50_000_000;

/// The most memory one function may use, in pages of 64 KiB: 16 MiB, as
/// `pw-dev-server` gives one run.
pub const PAGES: u64 = 256;

/// `module` as it was, but that it traps where it is charged for more than
/// `fuel`, or takes more than `pages` of memory. None where it is no module
/// the compiler makes.
pub fn metered(module: &[u8], fuel: i32, pages: u64) -> Option<Vec<u8>> {
    let mut out = Module::new();
    let mut meter = Meter {
        fuel: u64::try_from(fuel).ok()?,
        pages,
        left: None,
    };
    meter
        .parse_core_module(&mut out, Parser::new(0), module)
        .ok()?;
    meter.left?;
    Some(out.finish())
}

struct Meter {
    /// What it may yet be charged, less what it is charged as it begins.
    fuel: u64,
    pages: u64,
    /// The global that holds what is left; the next holds a copy's length
    /// while it is charged for. Each module the compiler makes has a global,
    /// where its free memory begins, and its code comes after its globals.
    left: Option<u32>,
}

impl Meter {
    /// Charges `cost`, one instruction that puts a number on the stack.
    fn charge(&self, body: &mut Function, cost: &Instruction<'_>) {
        // With no global the module is refused whole, by `metered`.
        let Some(left) = self.left else { return };
        for step in [
            &Instruction::GlobalGet(left),
            cost,
            &Instruction::I32LtU,
            &Instruction::If(BlockType::Empty),
            &Instruction::Unreachable,
            &Instruction::End,
            &Instruction::GlobalGet(left),
            cost,
            &Instruction::I32Sub,
            &Instruction::GlobalSet(left),
        ] {
            body.instruction(step);
        }
    }

    /// Charges for the bytes of the copy or the fill that comes next, whose
    /// number is on the stack, and leaves it there.
    fn charge_for_bytes(&self, body: &mut Function) {
        let Some(left) = self.left else { return };
        let bytes = left + 1;
        body.instruction(&Instruction::GlobalSet(bytes));
        self.charge(body, &Instruction::GlobalGet(bytes));
        body.instruction(&Instruction::GlobalGet(bytes));
    }
}

/// How many instructions a function holds outside its loops, and then each of
/// its loops, in the order they begin, outside the loops within it.
fn costs(body: &FunctionBody<'_>) -> Result<Vec<i32>, BinaryReaderError> {
    let mut costs = vec![0];
    // What each open block is counted in.
    let mut within = vec![0];
    for step in body.get_operators_reader()? {
        let now = within.last().copied().unwrap_or(0);
        match step? {
            Operator::Loop { .. } => {
                within.push(costs.len());
                costs.push(0);
            }
            Operator::Block { .. } | Operator::If { .. } | Operator::TryTable { .. } => {
                within.push(now);
            }
            Operator::End => {
                within.pop();
            }
            _ => {}
        }
        costs[now] += 1;
    }
    Ok(costs)
}

impl Reencode for Meter {
    type Error = Infallible;

    fn memory_type(&mut self, memory: wasmparser::MemoryType) -> Result<MemoryType, Error> {
        let mut memory = utils::memory_type(self, memory);
        self.fuel = self.fuel.saturating_sub(memory.minimum * 64 * 1024);
        memory.maximum = Some(memory.maximum.unwrap_or(self.pages).min(self.pages));
        Ok(memory)
    }

    fn table_type(&mut self, table: wasmparser::TableType) -> Result<TableType, Error> {
        self.fuel = self.fuel.saturating_sub(table.initial);
        utils::table_type(self, table)
    }

    fn parse_global_section(
        &mut self,
        globals: &mut GlobalSection,
        section: GlobalSectionReader<'_>,
    ) -> Result<(), Error> {
        utils::parse_global_section(self, globals, section)?;
        self.left = Some(globals.len());
        let number = GlobalType {
            val_type: ValType::I32,
            mutable: true,
            shared: false,
        };
        let fuel = i32::try_from(self.fuel).unwrap_or(i32::MAX);
        globals.global(number, &ConstExpr::i32_const(fuel));
        globals.global(number, &ConstExpr::i32_const(0));
        Ok(())
    }

    fn parse_function_body(
        &mut self,
        code: &mut CodeSection,
        written: FunctionBody<'_>,
    ) -> Result<(), Error> {
        let costs = costs(&written)?;
        let mut costs = costs.into_iter().map(Instruction::I32Const);
        let mut body = self.new_function_with_parsed_locals(&written)?;
        if let Some(cost) = costs.next() {
            self.charge(&mut body, &cost);
        }
        let mut reader = written.get_operators_reader()?;
        while !reader.eof() {
            let step = self.parse_instruction(&mut reader)?;
            if matches!(
                step,
                Instruction::MemoryCopy { .. }
                    | Instruction::MemoryFill(_)
                    | Instruction::MemoryInit { .. }
            ) {
                self.charge_for_bytes(&mut body);
            }
            body.instruction(&step);
            if matches!(step, Instruction::Loop(_))
                && let Some(cost) = costs.next()
            {
                self.charge(&mut body, &cost);
            }
        }
        code.function(&body);
        Ok(())
    }
}
