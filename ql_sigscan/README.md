# ql_sigscan

Finds functions in the Quake Live engine (`qzeroded.x64`) and in the game module (`qagamex64.so`) and turns them into
byte pattern signatures that shinqlx can search for at runtime. It is the tool to reach for when an engine update moved
a function, or when you want to hook a function that shinqlx does not know yet.

It reads the ELF files directly and never touches a running server. It has no dependency on shinqlx, so it also works
on a machine without a Quake Live installation, given the two files.

```
cargo build --release -p ql_sigscan
ql_sigscan verify ~/qlds/qzeroded.x64 signatures.txt
```

## Where the files come from

| File | Where |
|---|---|
| `qzeroded.x64` | The server directory of the dedicated server. It is stripped, but keeps `.eh_frame`, which gives the function boundaries. |
| `qagamex64.so` | Inside `baseq3/bin.pk3` (a zip), or the copy your server really loads. Take the version that runs, as the file in an old `bin.pk3` can differ from it. |

## Commands

| Command | Question it answers |
|---|---|
| `generate` | I know a function's address. What byte pattern finds it again? |
| `verify` | Do my stored patterns still find exactly one function in this binary? |
| `xref-string` | Which functions use this text? (Finds functions that are unknown by address.) |
| `call-table` | Which functions does the game module offer to the engine, and at which slot? |
| `import-slots` | Which functions of the engine does the game module call, and from where? |

All addresses are virtual addresses as `objdump -d` or Ghidra show them, written as `0x...`. The exit code is 1 when
something was not found, was ambiguous or could not be generated, so the tool works in scripts.

### Signature format

`generate` prints one line per function, `verify` reads the same lines. Empty lines and lines starting with `#` are
skipped.

```
Com_Printf b"\x41\x54\x55\x53\x48\x81\xec\x00\x00\x00\x00\x84\xc0\x48\x89\xb4\x24\x00\x00\x00\x00" b"XXXXXXX----XXXXXX----" @0x421170
```

The three parts are the name, the pattern and the mask. The mask has `X` where the byte must match exactly and `-`
where any byte matches. That is the same triple that `src/engine/patterns.rs` stores per function as `pattern()` and
`mask()`, so the two literals can be pasted into the match arms. The optional `@address` is where the function was when
the line was written; `verify` uses it to tell that a function moved.

How a signature is built: instructions are added one by one from the function start until the signature matches exactly
once in all executable segments. Displacements, immediates and relative call or jump targets become wildcards, because
they change whenever the binary is linked again. What is left are the opcodes and register choices.

### generate

```
ql_sigscan generate <ELF> NAME=0xADDRESS... [--list FILE] [--min-len 16] [--max-len 64] [--min-exact 12]
```

`--list` reads lines like `NAME 0xADDRESS` or `#define NAME 0xADDRESS`, which is the input format of minfuncfind.

| Option | Meaning |
|---|---|
| `--min-len` | The signature has at least this many bytes. |
| `--max-len` | It stops at the last instruction that fits. If it is still not unique, the function is reported as failed with the number of remaining matches. |
| `--min-exact` | At least this many bytes must match exactly. This keeps a signature from being unique but made of wildcards. Raise it for functions with many calls. |

A function that is shorter than `--min-len` is fine when it is unique at its end. A function that is identical to
another one (for example two scoreboards that differ only in a constant) cannot get a unique signature and is reported
with its candidates.

### verify

```
ql_sigscan verify <ELF> <SIGNATURES>
```

| Output | Meaning |
|---|---|
| `OK` | Exactly one match, at the stored address (or there is no stored address). |
| `MOVED` | Exactly one match, but at another address than `@address`. The signature still works; update the address. |
| `MISSING` | No match. The function changed, the signature needs to be generated again. |
| `AMBIGUOUS` | Several matches. shinqlx takes the first one, which may be the wrong function. |

Run it after every engine update, on the engine and on the game module, with the signatures of the matching file.

With `--strict` it also looks at the code of each function that was found and lists the displacements and immediates
that the signature keeps exact, although `generate` would make them wildcards:

```
OK        Rcon_SocketInit 0x44c12d
    exact immediate of Mov at +0x1, 4 bytes
```

Such constants (a stack frame size, the address of a string, a struct offset) change when the engine is linked again,
so an update can break the signature there. They are hints, not errors: a constant that never changes, like a flag,
is fine. With `--strict` the exit code is 1 if there is any such byte, so it suits a check after an update, not a
routine run. Without an update nothing changes, a binary that is not touched keeps all its signatures.

### xref-string

```
ql_sigscan xref-string <ELF> "text" [--substring] [--sign]
```

Looks for the text as a C string in the data of the binary and lists the functions that load its address. With
`--sign` it also generates a signature for each. Without `--substring` the text must be a whole string, as the linker
merges the ends of strings and a text can also appear inside a longer one.

```
string 0x51206b
function 0x44bfa0 size 0x274 referenced at 0x44bfbf
```

Pointers to the string in data (tables of names) are listed as `pointer to the string stored at ...`. Good search texts
are error messages, console commands and cvar names, as they identify one function. Texts that are used everywhere,
like `"%s"`, are of no help.

### call-table

```
ql_sigscan call-table <GAME_MODULE> [--entry 0xADDRESS] [--slots 64] [--sign]
```

A game module exports `dllEntry`. Its first instruction is `lea rax, [rip+table]`, and the table it points to is the
list of functions the engine calls: shutdown, init, run frame, client connect and so on. shinqlx reads this table at
the `lea` displacement (offset 3) and replaces entries to hook the game. The command finds the table, resolves each slot
through the relative relocations of the shared object and prints the function behind it:

```
entry 0x7f180, table 0x2cff00 (lea displacement at +3)
+0x00 -> 0x81090 function 0x81090 size 0x135
+0x18 -> 0x80220 function 0x80220 size 0xb1f
```

Use it to check the slot offsets (`OFFSET_INITGAME` and the others in `src/engine/qagame/module.rs`) after a game
update, and to see which other slots could be hooked. It stops at the first slot without a pointer. The command fails
with an error if the entry function does not start with a rip-relative `lea`; then the table has to be found by hand.

### import-slots

```
ql_sigscan import-slots <GAME_MODULE> [--entry 0xADDRESS] [--global 0xADDRESS] [--slot 0xOFFSET]...
```

The engine passes a table of its own functions to the game module in the second argument of `dllEntry`, and the module
stores it in a global. The game then calls `[table + slot]` to use an engine function. The command finds that global
(or takes `--global`), follows every load of it and lists the slots that are called, with the number of calls and
functions. Give `--slot` to see the calling functions of a slot with their addresses. shinqlx uses two of these slots
to receive the stats events (`EVENT_SLOT` and `REPORT_SLOT` in `src/engine/qagame/stats_feed.rs`).

```
import table global 0x2d8000
slot 0x40 (index 8): 2 calls in 1 functions
```

This is a heuristic: it follows a register that holds the table, or a register that holds the slot and is then called,
inside one function. It does not follow the table into other functions or through the stack, so a slot can have more
callers than shown. The slot offsets are only comparable between modules of the same version.

## Limits

- x86 and x86-64 ELF files only. `call-table` and `import-slots` need x86-64 (rip-relative addressing).
- The function boundaries come from `.eh_frame`. An address outside of it is shown as `no known function`.
- Strings are searched byte by byte; text in other encodings (UTF-16) is not found.
- A signature is unique in the file it was made from. Whether it stays unique in the next engine version can only be
  seen by running `verify` on that version.
