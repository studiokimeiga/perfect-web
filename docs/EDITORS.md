# Pleris in your editor

`pw lsp` is Pleris's language server: an editor starts it, and speaks to it over
standard input and output. It is in `pw` itself, so your editor and your terminal
use one compiler (ADR-0459).

It has:

- **what `pw check` finds**, as you type, with each finding's code, why it is
  refused and what to do;
- **a fix to apply**, where the repair is an edit and not advice in words;
- **what a name is**: a declaration's head with the effects it performs, or a
  value's type;
- **where a name is declared**, in your files and in the standard packages;
- **an outline** of a file, and **formatting** as `pw fmt` does it.

It has no completion, no rename and no list of a name's uses.

## Before you start

Build an optimized `pw`, and have it on your `PATH`, or write its whole path where
`pw` stands below:

```sh
cargo build --release -p pw-cli      # target/release/pw
```

Any build works. On an app of 6,800 lines, a check took 0.3 s with an optimized
`pw` and 2 s without. Keep the checkout: `pw` reads the standard packages from it.

An app has a `pleris.json` that says which files it is, as `pw new` writes one:

```json
{ "sources": ["."] }
```

Without one, a file is checked with the other `.pw` files of its directory.

## Neovim, 0.11 or later

In your `init.lua`:

```lua
vim.filetype.add({ extension = { pw = "pleris" } })

vim.lsp.config["pleris"] = {
  cmd = { "pw", "lsp" },
  filetypes = { "pleris" },
  root_markers = { "pleris.json", ".git" },
}
vim.lsp.enable("pleris")
```

Neovim's own keys then work: `K` says what a name is, `CTRL-]` goes to where it is
declared, `gra` offers a fix, `gO` shows the outline.
`:lua vim.lsp.buf.format()` formats the file. To format at each save:

```lua
vim.api.nvim_create_autocmd("BufWritePre", {
  pattern = "*.pw",
  callback = function() vim.lsp.buf.format() end,
})
```

`:checkhealth vim.lsp` says whether the server runs.

## Helix

In `languages.toml`, in Helix's configuration directory, or in `.helix` in your
project:

```toml
[language-server.pleris]
command = "pw"
args = ["lsp"]

[[language]]
name = "pleris"
scope = "source.pleris"
file-types = ["pw"]
roots = ["pleris.json"]
comment-tokens = "//"
indent = { tab-width = 4, unit = "    " }
language-servers = ["pleris"]
auto-format = true
```

Helix reads a project's own `.helix/languages.toml` only once you trust the project:
newer versions ask for `:workspace-trust`.

`Space k` says what a name is, `g d` goes to where it is declared, `Space a`
offers a fix, `Space s` shows the outline, and `:format` formats the file.
`hx --health pleris` says whether `pw` is found.

There is no syntax highlighting for Pleris in either editor yet.

## Another editor

Any editor that speaks the Language Server Protocol can start `pw lsp` for `.pw`
files, with no settings, if it reads an outline as a tree (`DocumentSymbol`) and a
fix as an edit (`CodeAction`), as editors of the last years do. It answers `textDocument/hover`, `definition`,
`documentSymbol`, `formatting` and `codeAction`, and publishes diagnostics.

These settings were written from each editor's documentation in December 2026, and
have not been run in either editor. The server's tests speak the protocol to it.

## When nothing shows

- **A name says nothing** while the file does not parse, or while another file of
  the app never has since it was opened, or where the compiler itself knows no
  type. It never guesses.
- **What is wrong with `pleris.json`** is said in each open file of the app.
- **What the server says for itself** goes to standard error, which Neovim keeps in the
  file that `:lua print(vim.lsp.log.get_filename())` names, and Helix in the one
  `:log-open` opens.
