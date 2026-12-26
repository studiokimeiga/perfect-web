//! **A function that is run here ends.** What a page works out is the
//! reader's own code, and it may recurse without end, or for longer than
//! anyone waits. A server stops such a run by its deadline. A browser's page
//! cannot: stopping a thread does not stop WebAssembly in every engine
//! (WebKit's runs on). So the function counts what it does, and stops itself.
//! The compiler's module is written again with a count of steps, one spent as
//! each function is entered and at each turn of a loop, and with a most that
//! its memory may be. Where either runs out it traps, as WebAssembly does.

use std::convert::Infallible;

use wasm_encoder::reencode::{Error, Reencode, utils};
use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, Function, GlobalSection, GlobalType, Instruction,
    MemoryType, Module, ValType,
};
use wasmparser::{FunctionBody, GlobalSectionReader, Parser};

/// How many calls and turns of a loop one function may take: well under a
/// second's on a laptop. A count, so that a program answers alike everywhere.
const STEPS: i32 = 20_000_000;

/// The most memory one function may use, in pages of 64 KiB: 64 MiB.
const PAGES: u64 = 1024;

/// `module` as it was, but for that it ends. None where it is no module the
/// compiler makes.
pub(crate) fn metered(module: &[u8]) -> Option<Vec<u8>> {
    let mut out = Module::new();
    let mut meter = Meter { left: None };
    meter
        .parse_core_module(&mut out, Parser::new(0), module)
        .ok()?;
    meter.left?;
    Some(out.finish())
}

struct Meter {
    /// The global that holds how many steps are left. Each module the
    /// compiler makes has a global, where its free memory begins, and its
    /// code comes after its globals.
    left: Option<u32>,
}

impl Meter {
    fn spend(&self, body: &mut Function) {
        // With no global the module is refused whole, by `metered`.
        let Some(left) = self.left else { return };
        for step in [
            Instruction::GlobalGet(left),
            Instruction::I32Eqz,
            Instruction::If(BlockType::Empty),
            Instruction::Unreachable,
            Instruction::End,
            Instruction::GlobalGet(left),
            Instruction::I32Const(1),
            Instruction::I32Sub,
            Instruction::GlobalSet(left),
        ] {
            body.instruction(&step);
        }
    }
}

impl Reencode for Meter {
    type Error = Infallible;

    fn memory_type(&mut self, memory: wasmparser::MemoryType) -> Result<MemoryType, Error> {
        let mut memory = utils::memory_type(self, memory);
        memory.maximum = Some(memory.maximum.unwrap_or(PAGES).min(PAGES));
        Ok(memory)
    }

    fn parse_global_section(
        &mut self,
        globals: &mut GlobalSection,
        section: GlobalSectionReader<'_>,
    ) -> Result<(), Error> {
        utils::parse_global_section(self, globals, section)?;
        self.left = Some(globals.len());
        globals.global(
            GlobalType {
                val_type: ValType::I32,
                mutable: true,
                shared: false,
            },
            &ConstExpr::i32_const(STEPS),
        );
        Ok(())
    }

    fn parse_function_body(
        &mut self,
        code: &mut CodeSection,
        written: FunctionBody<'_>,
    ) -> Result<(), Error> {
        let mut body = self.new_function_with_parsed_locals(&written)?;
        self.spend(&mut body);
        let mut reader = written.get_operators_reader()?;
        while !reader.eof() {
            let step = self.parse_instruction(&mut reader)?;
            body.instruction(&step);
            if matches!(step, Instruction::Loop(_)) {
                self.spend(&mut body);
            }
        }
        code.function(&body);
        Ok(())
    }
}
