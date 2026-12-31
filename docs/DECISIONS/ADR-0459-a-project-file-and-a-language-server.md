# ADR-0459: a project file, and a language server that says what `pw check` says

Status: proposed 2026-12-27. Milestone E14, task 1 (charter §14: "Build an LSP"), which
`docs/milestones/E14.md` puts after its gate items. Builds on ADR-0361 (one validation, for
check and build), ADR-0429 (a whole app's sources) and ADR-0321 (a note names its file).

## Context

An editor shows nothing of Pleris. A developer runs `pw check` and names every file of the
standard packages and then their own. Nothing says which files are one program, so an editor
opening one of them could not know what to check it with.

## Decision

1. **A project file, `pleris.json`, says which files are a program.** It is in the app's own
   directory:

   ```json
   { "sources": [".", "../shared/kinds.pw"], "schema_lock": "schema.lock" }
   ```

   - `sources` is a list of `.pw` files and of directories, each read whole, from the
     project file's place. `schema_lock` may be left out.
   - **What is wrong with it is refused**, by its name: a key it does not have, a source that
     is not there, a directory that holds no program. A mistyped `schema_lock` passed by
     would leave tables held to nothing.
   - **A directory is read for its `.pw` files, those of its directories too**, and not for
     a tool's: a name that starts with a dot, or `node_modules`. Emacs marks a file that is
     not saved with a link to nothing called `.#app.pw`. A directory is read once, however
     many links lead to it. What a build writes needs no rule, since it holds no `.pw` file,
     and an app may call a directory of its own `dist`.
   - **A project's files are checked in the order of their paths**, whatever order `sources`
     is in, so that a terminal and an editor blame the same one of two.
   - It is JSON because `pw` reads JSON already. TOML would be a dependency more.
2. **`pw check DIR` checks a whole app**: what the project file in `DIR` names, or each
   `.pw` file under it where there is none, with the standard packages added.
   `pw build --dist` reads the same, so the two speak of one program. Files given by name are
   checked as they always were, with nothing added and no project file read.
   `--schema-lock` is held to over the project's.
   `pw test DIR` (ADR-0465) reads the same app, and is held to the same schema lock;
   it takes no `--schema-lock` of its own.
3. **The language server is `pw lsp`**, in `pw` itself, over standard input and output. There
   is one binary, so an editor and a terminal cannot have two compilers. It adds no
   dependency: the protocol is JSON behind a length, and `serde_json` is here.
4. **It makes the full check**, the one `pw check` makes, backend refusals included. What an
   editor passes, `pw check` passes.
5. **It says diagnostics**: each finding with its code, why and what to do, and its notes
   in the files they are in.
   - **Which program a file is part of** is the nearest project file's above it, where that
     names the file; else that of a project elsewhere which names it, once a file under that
     project has been opened; else the `.pw` files of the file's own directory, and not of those under
     it, since nothing says they are one program. A project that cannot be read keeps the
     files it last named, and each is told that it is not checked, and why. Of two projects
     that name a file, the one that can be read has it. What a directory says of a file that
     a project names is passed by while a file of that project is open, and not after. `pw
     check DIR` does read them: there a person named the directory. A buffer never saved is
     checked alone.
   - **A nearest project that has never said what it names has what is under it**: its file
     could not be read since the server started, and its own directory is the best guess.
     Those files are told that they are not checked, and why.
   - **What is open is read as the editor holds it**, and the rest from the disk before each
     check, so nothing watches files. What another program writes is seen at the next edit
     or save.
   - **It checks once nothing has changed for 150 ms.** One check at a time, which nothing
     stops. What came while it ran is read before anything is told, and where that changed a
     file, nothing is told and it checks again.
   - **A file that does not parse shows its own errors, and the rest is checked beside the
     last of its texts that did.** This is the one difference from `pw check`, which refuses
     the program: there, each file that imports a half-typed one is told its import is
     missing. A file that never parsed is told as `pw check` tells it.
   - **What cannot be checked is said in each open file**: a project file that is wrong, a
     source that cannot be read, the compiler stopping on a bug. An editor that showed
     nothing would be read as one that found nothing.
   - **`pw` runs on a stack of 256 MB**, whatever the command. A thousand levels of
     parentheses filled the 8 MB a process starts with, which no guard can catch, and would
     have ended an editor's server. 12,000 now pass, where `pw` is not optimized, and
     what is nested as deep in other ways is slow before it is too deep.
   - **Asked for an outline**, it gives what the file declares, with a record's fields, a
     type's cases and what a page declares in it, and nothing the compiler wrote for a table.
     A text that does not parse gives what can still be read.
   - **Asked to format**, it gives one edit of the whole text, what `pw fmt` writes; none
     where that is what is there, and no answer for a text that does not parse. A text that
     would say something else formatted is refused, as `pw fmt` refuses it (ADR-0276). The
     editor's tab size is passed by: there is one form.
   - **A formatted file has one line ending**, `\r\n` or `\n`: its own, and where it has both,
     the one that most of its lines have (`\n` where as many have each). `pw fmt` does the
     same. A string over several lines holds its line endings, so they stay as written.
   - **A fix is offered where the checker wrote an edit** (`Repair.replacement`): today of
     one finding, a cache scope that is too wide (PW5001). A repair in words is in the
     message and is no fix.
   - **What a name is, and where it is declared, is read from the program as it was
     checked**: its bindings, its types, its namespaces and its effects, and never the name's
     spelling. Over a declaration it says the head with the effects it performs, over a value
     its type. Where the program does not say, there is no answer. A name in a clause is
     looked for in that clause's namespace, and what the compiler wrote for a table goes to
     the table. The core gives its checked files (`CheckSession::units`) and nothing else
     was added to it.
   - **Those are answered of a text that was checked as it is shown.** In a file that does
     not parse there is no answer, and a place in one is given only where the name is there
     still.
   - **What is asked of the program waits for its check**, where one is due: an answer of the
     text before would put its edit in the wrong place. The editor may cancel it. Where the
     file it was asked of is edited meanwhile, its place is of a text that is gone, and it is
     answered so (`ContentModified`). One that waits when the server is shut down is told so.
   - **It opens no connection and keeps nothing on disk**, and what it logs holds no text of a
     program.
6. **`pw new NAME` writes an app to start from**: the notes that the guide's lessons end
   with, byte for byte, their `pleris.json`, a `.gitignore` for `dist/`, and a `README.md`
   that says how to check, build and serve it.
   - `NAME` is a directory that is not there, or is empty (`pw new .`). Nothing that is
     there is written over.
   - Where a file cannot be written, what was made is removed again, and that alone. An app
     is not written where the packages or the runtime it needs are not there.
   - Its readme is committed with it, so it holds no path of the machine that wrote it.
   - It installs nothing, starts no repository and asks nothing.
   - **The app needs the checkout `pw` was built in**: the standard packages, the runtime
     and the server are read from it. A `pw` that is installed by itself is another
     decision.
7. **How an editor is set up is in `docs/EDITORS.md`**, for Neovim and Helix, from their
   own documentation.

## Measured

2026-12-27, an M3 Max under load (17 to 19), the median of fifteen edits, each of one file.
The session keeps each other file as it was lowered (`CheckSession`).

| program | lines, with the packages | optimized | its semantic half | as `cargo build` makes it |
|---|---|---|---|---|
| `examples/notes` | 1,658 | 13 ms | 7 ms | 77 ms |
| the store | 6,760 | 298 ms (at most 315) | 133 ms | 2,023 ms |

So there is one check and not two. Telling the semantic half first would save the largest
program 165 ms, and would tell a program the backend refuses that it is well for as long.
**An editor on a program of the store's size wants an optimized `pw`.** What a session keeps
saves little: 306 ms where a check from nothing is 314. The time is in checking the whole
program, not in reading it. `measure_an_editors_checks`, in `check_latency.rs`, measures it again.

## Not decided, or not covered

- **A check that can be stopped**, or that checks only what an edit reaches. The store's
  third of a second is where it would be felt first.
- **A related note in an editor that shows none** is not repeated in the message.
- **Windows' paths** in a file's URI.
- **No editor has been run against it.** The tests speak the protocol, read against its
  specification (3.17), and the settings in `docs/EDITORS.md` are from the editors' own
  pages.
- **A key written twice** in a project file is read as its last, as `serde_json` reads it.
- **`pw diff` and the other commands** do not read a project file.

## Tests

`compiler/pw-cli/tests/project.rs`, six cases, each through the binary.
`scripts/project_file_mutations.py` undoes eighteen rules, one at a time. Evidence:
`docs/evidence/E14/project-file.txt`.

`compiler/pw-cli/tests/lsp.rs`, twenty-two cases, speaks to the real `pw lsp`. In
`compiler/pw-cli/src/lsp`, one server is given in turn every program of the guide and the
corpus that parses, and says of each the codes and the places that a first check says.
`scripts/language_server_mutations.py` undoes seventy-three rules. Evidence:
`docs/evidence/E14/language-server.txt`.

`compiler/pw-cli/tests/new.rs`, two cases, each outside the repository, and
`scripts/new_app_mutations.py`, thirteen rules. Evidence: `docs/evidence/E14/new-app.txt`. A
third serves the app and fetches its first page. It needs `pw-dev-server`, so it is run
apart, by `just e14-new-app-served`.
