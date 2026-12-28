# colrm — Current Working & Connection Status

## Component

- **Name:** colrm
- **Description:** util-linux `colrm(1)` port — filter out specified columns from stdin
- **Manifest:** `COMPONENT.toml`
- **Agent rules:** `AGENTS.md`

## Working status

- Implementation: faithful port of util-linux 2.41.3 `text-utils/colrm.c`.
- Engine (`src/lib.rs`): wide-char column filter via the same libc
  primitives the C code uses — `setlocale(LC_ALL, "")`, `fgetwc`,
  `putwc`, `wcwidth` (declared as extern "C" since the `libc` crate
  does not expose wide stdio; real `stdin`/`stdout` globals keep
  buffering and the `close_stdout` write-error path identical).
  Faithful `ul_strtou64` base-10 port for the column arguments
  (strtoimax negativity pre-check → `ERANGE`; strtoumax `ERANGE`
  before end-pointer junk check → `EINVAL`).
- CLI (`src/main.rs`): permuting `getopt_long` semantics — every
  option outcome exits inside the getopt loop, so only the first
  option/`--` element matters; `--` permutes to `argv[1]` making
  `first argument: '--'` the universal result; `POSIXLY_CORRECT`
  switches to stop-at-first-operand scanning.
- Verification: 316 differential invocations **byte-identical**
  (stdout+stderr+rc) vs `/usr/bin/colrm` (util-linux 2.41.3) covering
  column ranges, tabs/backspaces, wide/combining chars, invalid UTF-8
  (`fgetwc() failed`), all getopt diagnostics, `--` permutation,
  POSIXLY_CORRECT, and arg-parse ERANGE/EINVAL paths. `/dev/full`
  write-error path verified.
- Gates: `cargo build`, `cargo test` (21 tests), `cargo clippy
  --all-targets -- -D warnings`, `cargo fmt --check` — all green.

## Contract

- Provides: `colrm`, `sigmaos-colrm`
- Depends on: none (libc only)
- Interconnect hook: `tools-sigmaos.sh`
