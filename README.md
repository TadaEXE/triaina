# Triaina

Triaina is a declarative block-diagram language for balanced ternary circuits.

## Build

Use a stable Rust toolchain with Cargo and Rust 2024 edition support.
Run all commands from the repository root. Cargo generates the parser during the build.

```bash
cargo build --locked
```

## Run

The native CLI builds as `target/debug/triaina`. From the repository root, try

```bash
cargo run -- check examples/counter.tri
cargo run -- run examples/counter.tri --ticks 101 --at 20:t+ --at 45:t0
cargo run -- test examples/adder.tri
```

The counter starts at zero and changes on the first rising edge. Each record
contains the completed tick, output label and resolved value.

```text
-1 Q 0
25 Q +
```

- `check FILE` loads relative imports and compiles the program without simulation.
- `run FILE` emits initialization and advances one tick by default. Use
  `--bench NAME` to select among benches, `--ticks N` to execute ticks 0 through
  N−1, and `--every-step` to include unchanged values. Repeat `--at TICK:KEYVALUE`
  to schedule inputs. Use `--hz N` to pace tick starts at up to N per second.
  Diagnostics go to stderr.
- `test FILE` runs table and sequential tests, returning failure on mismatch.
  `--limit N` bounds ticks per row or sequential test (default 1,000,000).

### Example circuits

Every top-level file in [examples/](examples/) includes a bench and tests.
Use `cargo run -- tui examples/wildcards.tri` to explore a circuit or
`cargo run -- test examples/wildcards.tri` to check its behavior.

| Example | What to try |
| --- | --- |
| [Wildcards](examples/wildcards.tri) | Enter `a+` and `b-`, then `:s`. The first matching arm wins. |
| [Full adder](examples/adder.tri) | Compare sum and carry after one and two ticks. |
| [Counter](examples/counter.tri) | Watch a register sample on rising clock edges. |
| [Latch](examples/latch.tri) | Step after `s+`, then after `s0`. The feedback loop holds its value. |
| [Shared bus](examples/shared_bus.tri) | Drive opposite values to produce a runtime fault, then release one driver. |
| [Vectors](examples/vectors.tri) | Reverse a vector and pad with released trits. |
| [Adapter](examples/adapter.tri) | Follow the duplicated middle lane in `:graph`. |
| [Pipeline](examples/pipeline.tri) | Enable `:watch` and edit the imported [gate](examples/lib/logic.tri). |

The [faulty examples](examples/faulty/) each demonstrate a compile error.
Run `cargo run -- check examples/faulty/shadowed_arm.tri` to see an explicit
arm rejected after a wildcard. The first comment identifies the expected
diagnostic. Run `cargo test -p triaina-cli --test cli examples` to verify both
the working examples and the expected failures.

### Terminal dashboard

```bash
cargo run -- tui examples/counter.tri
```

The dashboard opens paused at tick `-1`. Type `t+` and press **Enter**.
The input appears under **NEXT**. Press **Tab** to commit it at tick 0,
then type `:25` and press **Enter**. At tick 25, the first rising clock edge
changes `Q` to `+`. The trace shows the latest tick on the right.

| Control | Action |
| --- | --- |
| Space or F5 | Run or pause. Continuous playback defaults to 10 Hz. |
| `:hz` or `:hz N` | Show the current rate or set it without pausing. For example, `:hz 50` targets 50 ticks per second. |
| Tab, `:step` or `:s` | Advance one tick. |
| `:advance N` or `:N` | Advance N ticks. Space interrupts a long advance. |
| `:show` or `:ls` | Pause and inspect connected inputs, full output vectors and fault locations. |
| F2 or `:graph` | Toggle the live circuit graph without changing playback. |
| `:reload` | Recompile the entry file and its imports from disk. |
| `:watch` | Toggle automatic reload on save. Watching starts off. |
| `:reset` or `:r` | Return to initialization and clear queued manual inputs. |
| F1, `:help` or `:?` | Pause and show input keys, trace symbols and shortcuts. |
| ↑ / ↓ | Recall previous entries or scroll an open panel. |
| PgUp / PgDn | Scroll signals. Hold Shift to scroll activity. |
| Esc | Close a panel, clear the command bar or pause playback. |
| `:quit` or `:q` | Exit and restore the terminal. |

Press Enter after input records and colon commands. Use `--hz N` at startup or `:hz N` during a session to pace both playback and multi-tick advances. Rates must be whole numbers from 1 to 1,000,000,000 Hz. The dashboard retains the most recent
160 ticks and 160 activity records. Use a terminal at least 42 columns wide
and 13 rows tall. At 80 × 24 the shortcut panel is visible on the counter.

`run FILE --interactive` opens the same dashboard when stdin and stdout are
terminals. With redirected I/O it accepts line commands and prints plain text.
For example, try `printf 't+\n:26\n:ls\n:q\n' | cargo run -- run examples/counter.tri --interactive`.

### Live graph

Type `:graph` in the dashboard. Each junction shows the contributing drivers
on the left, the resolved trit in the middle and the consumers on the right.
Branches represent shared wiring. Each vector lane has its own trit index.
The selected driver's source location appears below the graph.

Use ↑/↓ to select a branch, → to follow a gate or register to its output, and
← to retrace your path. PgUp/PgDn move five rows. Step with Tab or run with
Space as usual. F2 or `:graph` returns to the dashboard. The graph shows the
flattened executable circuit, so transparent wiring adds no nodes.

### Reloading source files

Use `:reload` once or enable `:watch` to poll the entry file and its imports
every 150 ms. Reload begins after one unchanged poll following an edit.
Both commands also work in line-based interactive sessions.

Successful reloads keep the bench name, rate and scheduled `--at` records.
The simulation pauses at tick -1 with fresh state, history and graph.
If compilation fails, the selected bench disappears or scheduled inputs become
invalid, the previous simulation stays active. Use `:ls` to read the diagnostic.
Save a fix while watching or run `:reload` again to retry.

## Workspace

The root library compiles in-memory documents and runs simulations. The CLI
owns files and terminal I/O. See [architecture notes](ARCHITECTURE.md) for
current limits and planned editor features. The LSP and Wasm adapters are stubs.
Check the portable targets with

```bash
rustup target add wasm32-unknown-unknown
cargo build --locked --target wasm32-unknown-unknown -p triaina -p triaina-lsp -p triaina-wasm
```

## Tests

Run the full suite, including the parser and runtime integration tests.

```bash
cargo test --workspace --locked
```

## Triaina — Language Specification

The compiler fixes topology and widths. The runtime evaluates gates and registers in discrete ticks.

### 1. Trits, vectors, and widths

A **TritVector** contains one or more trits. Each output trit drives one state.

| State | Meaning |
| --- | --- |
| `-`, `0`, `+` | Known balanced ternary values |
| `u` | Unknown |
| `e` | Fault |
| `z` | Released driver (high impedance) |

Quote vectors (`'+u0z'`, `'uu'`). Scalars accept either spelling (`z` or `'z'`). Zero actively drives the net.

Inputs read resolved values (§3), which exclude `z`.

#### Width inference and explicit resizing

Widths must match exactly. Use `:4` for a fixed width, `:?` for an independent unknown, or `:#n` to bind and reuse a width within one block instance.

**Metaprogramming** uses `#n` for parameters and `#(...)` for calculations such as `data[#(#n - 1)]`. Numeric literals and arithmetic inside directives need no wrapper.

Propagate equalities across connections and shared parameters in either direction. Declarations, annotations, literals and register initializers supply widths. Evaluate expressions as operands become known. Reject conflicts and unresolved widths. Never solve backwards from `:#(#n + 1)` to `#n`.

`a % b` concatenates in written order. `#repeat(value, count)` repeats the same wires. Counts must be nonnegative. Zero requires a nonempty enclosing concatenation. Pad explicitly with `z` for release or `0` for active zeros.

```tri
block(in data:#n, out bus:#m)
pad_bus {
  #assert(#m >= #n);
  #repeat('z', #m - #n) % data >> bus;
}
```

At width four, `'0+'` becomes `'zz0+'`.

#### Indexing and compile-time expressions

Apply Python indexing and slicing in **right-to-left index order**. Index zero is rightmost. Negative indices count from the other end. Slices clip bounds, exclude the stop and default to step one. The first selection becomes index zero. Reject out-of-range scalar indices, zero steps and empty slices.

For `v = '+0-'`, `v[-1]` is `+`, `v[:-1]` is `'0-'`, and `v[::-1]` is `'-0+'`.

Compile-time arithmetic uses exact rationals. Widths, indices, counts and ticks require integers. Division by zero and failed `#assert` comparisons are compile errors. Signals cannot determine topology.

Identifiers match `[A-Za-z_][A-Za-z_0-9]*` case-sensitively. Reserve `u`, `e` and `z` as trits. Thus `uu` names a signal and `'uu'` denotes a vector. Context distinguishes numbers, keys and signals.

### 2. Gates

`gate(N)` takes a positive compile-time input count. Cover every combination of `-`, `0`, `+` in source order. Explicit rows must match an unassigned combination. Wildcards (`_`) assign all remaining matches, possibly none. Rows emit a known trit or `z`.

Each gate stage is stateless and costs one tick. Use `>>` chains. Nested calls are invalid.

```tri
gate(1) rot {
  (-) >> 0;
  (0) >> +;
  (+) >> -;
}

gate(2) hs {
  (+, +) >> -;
  (-, -) >> +;
  (+, -) >> 0;
  (-, +) >> 0;
  (+, 0) >> +;
  (-, 0) >> -;
  (0, +) >> +;
  (0, -) >> -;
  (_, _) >> 0;
}

gate(3) carry {
  (+, +, +) >> +;
  (+, +, 0) >> +;
  (+, 0, +) >> +;
  (0, +, +) >> +;
  (-, -, -) >> -;
  (-, -, 0) >> -;
  (-, 0, -) >> -;
  (0, -, -) >> -;
  (_, _, _) >> 0;
}

gate(1) pull_low {
  (+) >> 0;
  (_) >> z;
}
```

Gates operate per trit across equal-width inputs and output. Any `e` yields `e`. Substitute all known values independently for each `u`. Emit a unanimous result (including `z`), otherwise `u`. Even `|a, a|` gives an equality gate two independent unknowns when `a` is unknown.

### 3. Chains, connections, and resolution

A **chain** is a flat, ordered sequence of vectors. Bundles flatten recursively, including in adapters. If `@pair` has two members and `c` is a vector, `|@pair, c|` has three. `>>` matches members to ports in declaration order. Arity must match.

```tri
block(in a:1, in b:1, out result:1)
combine_pair {
  |a, b| >> hs >> result;
}

block(in a:1, in b:1, out result:2)
join_pair {
  a % b >> result;
}
```

Address ports by name (`ff.in.clk`, `ff.out.q`) or zero-based position per direction (`ff.in.1`). `ff.out` abbreviates a sole output. Connect every instance input to exactly one net and every declared block output to a net.

**Electrical nets** merge transitively per trit across shared endpoints and block boundaries. Ignore redundant links. Computation separates inputs from outputs. In `a >> x; a >> y; b >> y;`, opposite drives on `a` and `b` short the net. Both `x` and `y` read `e` at runtime.

#### Inline adapters

Adapters rebuild chains from zero-based incoming members (`$n`), literals, named chains, their members and slices.

```tri
block(in a:1, in b:1, in c:1, out x:1, out y:1)
adapter_demo {
  |a, b, c| >> @signals:(1, 1, 1);
  @signals >> |$2, $0| >> hs >> x;
  @signals >> |@signals.1, $0| >> hs >> y;
}
```

Reordering, omitting, inserting or duplicating members preserves driver identity, release and provenance.

#### Named connections

`>> @name` labels a chain once per scope. References may precede the declaration. Use `@name` for the chain, `@name.0` for its first member and `@name.0[2]` for that member's trit 2.

```tri
block(in a:1, in b:1, out x:1, out y:1)
sharing_demo {
  a >> rot >> @shifted >> x;
  |@shifted.0, b| >> hs >> y;
}
```

Annotate one width (`@single:4`) or one per member (`@bus:(1, 4, 2)`). Parameters and computed widths are valid.

```tri
block(in value:#n, out result:#n)
forward {
  value >> @signal:#n >> result;
}
```

#### Trit-wise connection resolution

Ignore released drivers (`z`). Apply the first matching rule per trit.

1. Any `e` or conflicting known drives yield `e`.
2. Any `u` yields `u`.
3. Agreeing known drives yield their common value.
4. An undriven net yields `u`.

```text
Driver A:  +0-z
Driver B:  z0+-
Connection: +0e-
```

```tri
block(in enable_a:1, in enable_b:1, out bus:1)
shared_pull_low {
  enable_a >> pull_low >> bus;
  enable_b >> pull_low >> bus;
}
```

With known enables, either pull drives `0`. Two releases resolve to `u`. A simultaneous `u` or `e` overrides `0`.

### 4. Blocks and feedback

Each inline block creates a fresh instance. `with(Type name, ...)` declares reusable block or register instances. Recursive instantiation is invalid.

```tri
block(in a:1, in b:1, in cin:1, out sum:1, out cout:1)
full_adder {
  |a, b| >> hs >> @ab;
  |@ab.0, cin| >> hs >> sum;
  |a, b, cin| >> carry >> cout;
}
```

Feedback uses ordinary scheduling. Sources and committed node outputs hold state. Nets resolve current contributions without delay.

```tri
gate(2) latch_logic {
  (+, _) >> +;
  (-, _) >> -;
  (0, -) >> -;
  (0, 0) >> 0;
  (0, +) >> +;
}

block(in s:1, out q:1)
latch {
  |s, q| >> latch_logic >> q;
}
```

`+` and `-` set the latch. `0` holds its value, initially `u`.

### 5. Tick scheduler and registers

Blocks expand into gates and registers. Wiring, adapters, concatenation, slicing, forwarding and resolution cost no ticks.

**Tick -1** initializes bench and test inputs (default `0`), clocks (`-`), registers (their initializers), literals (constant) and gate outputs (`u`). Block ports add no drivers. Resolve nets, expose the snapshot and queue every gate for tick 0.

1. Apply tick `k` inputs and clock edges. Resolve nets and queue affected consumers for this tick.
2. Evaluate each queued node once against that snapshot. Rising-edge registers sample now.
3. Commit simultaneously, resolve nets and queue affected consumers for tick `k + 1`.
4. Emit observations and advance the tick.

Deduplicate both queues. Only resolved input changes schedule consumers, regardless of driver or provenance changes. Evaluation order cannot affect results.

Empty queues await source events. Oscillators may run indefinitely. For `a >> rot >> rot >> result;` with `a` held at `+`:

| Tick | First gate | Result |
| --- | --- | --- |
| -1 | `u` | `u` |
| 0 | `-` | `u` |
| 1 | `-` | `0` |

Block boundaries do not synchronize outputs. In `full_adder`, `cout` can change one tick before `sum` settles. Intermediate changes are observable.

#### Clocks and registers

`clock(P, D)` takes a positive integer period and rational duty percentage (`0 < D < 100`). Both phase lengths must be positive integers at compile time. High lasts `H = P × D / 100`, low lasts `L = P − H`. Edges rise at `L` and fall at `P`, repeating every period.

`register(initial)` fixes data width and initial output (possibly `z`). On a `-` to `+` edge at `in.1`, sample resolved data at `in.0`. Hold `out` between rising edges.

Clock inputs require one unchanged trit from exactly one clock generator. Transparent routing, including `sys_clk[0]`, is valid.

A same-tick source change reaches a register directly. An intervening gate still presents its previous output.

```tri
gate(2) counter_logic {
  (-, _) >> 0;
  (0, -) >> -;
  (0, 0) >> 0;
  (0, +) >> +;
  (+, -) >> 0;
  (+, 0) >> +;
  (+, +) >> -;
}

block(in t:1, in clk:1, out q:1)
counter
with(register(0) state) {
  |t, state.out| >> counter_logic >> state.in.0;
  clk >> state.in.1;
  state.out >> q;
}
```

### 6. Benches, I/O, and runtime control

Each bench run creates fresh local inputs, outputs and clocks.

```tri
bench("count") with(counter ff) {
  input('t') t_key;
  clock(50, 50) sys_clk;
  output("Q") q_out;

  t_key >> ff.in.t;
  sys_clk >> ff.in.clk;
  ff.out.q >> q_out;
}
```

Inputs default to a single `0`. An optional initializer fixes width and value, including `z`. Keys and output labels must each be unique. Keyboard records contain one key character, exactly one symbol per trit and a newline. Diagnose malformed records without changing state.

Outputs infer width and read resolved values. Both modes emit tick `-1`. Then `changes` reports only changes and `every_step` reports every tick. Emit tick, name and value in declaration order.

Events arriving mid-tick target the next unstarted tick. The last record per input per tick wins. Recording tick assignments enables deterministic replay.

The runtime API supports stepping one or more ticks, injecting inputs, inspecting outputs, diagnostics and completed ticks, subscribing to changes and starting or pausing paced execution. The host sets a minimum target interval between tick starts. Overruns never interrupt a tick. The terminal host exposes stepping, inputs, watched outputs and faults.

### 7. Namespaces and imports

Namespaces may nest and reopen. Unqualified lookup searches outward to global scope. Qualify names relatively (`logic::neg`) or absolutely (`::logic::neg`).

```tri
namespace logic {
  gate(1) neg {
    (-) >> +;
    (0) >> 0;
    (+) >> -;
  }
}

namespace circuits::demo {
  block(in value:1, out result:1) invert {
    value >> ::logic::neg >> result;
  }
}
```

`import "name.tri";` resolves relative to the importing file. Load each canonical file once. Imports preserve namespaces without re-exporting names. Diagnose cycles, duplicate qualified definitions and ambiguous references. Hosts and runners select benches and tests across all reachable files. Circuits cannot instantiate them.

### 8. Tests

**Table tests** require an acyclic, register-free flattened graph. For each row, initialize a fresh instance at tick `-1`, run until the queue empties and compare final outputs.

```tri
test("full_adder table") full_adder {
  (|+, 0, -|) >> (|0, 0|);
  (|+, +, +|) >> (|0, +|);
  (|-, -, -|) >> (|0, -|);
  (|+, +, 0|) >> (|-, +|);
}
```

**Sequential tests** include the final tick. Each scripted source starts at zero. Its first written assignment fixes the width for all assignments. Clocks and outputs follow bench rules.

```tri
test("counter steps") until 100 with(counter ff) {
  clock(50, 50) sys_clk;
  output("Q") q_out;
  script {
    0:  t 0;
    20: t +;
    45: t 0;
  }
  t >> ff.in.0;
  sys_clk >> ff.in.1;
  ff.out >> q_out;
  expect {
    25: q_out +;
  }
}
```

`expect` matches the entire ordered `changes` trace by endpoint identifier, excluding tick `-1`. Report mismatches with endpoint, tick, expected and actual values. Tools may generate expectations from traces. External runners handle compilation failures.

### 9. Diagnostics and tooling

Faults record source, tick and reason. Contention identifies drivers and trit indices. Node provenance reflects the last evaluation, net provenance the current drivers. Provenance alone never triggers output changes.

Editors share the authored graph, including hierarchy, ordered ports, wiring, adapters, widths and endpoints. Store layout separately. Compilation maps source locations to concrete nodes, persistent port states and resolved nets. Transformations must preserve sharing and observable timing.

Conformance tests should check truth-table completeness and unknowns (including unanimous `z`), widths, routing, contention, feedback, scheduling, initialization, clocks, registers, bench isolation, both test modes, namespaces and diagnostics.

Reserved keywords: `gate`, `block`, `with`, `namespace`, `in`, `out`, `register`, `clock`, `input`, `output`, `bench`, `test`, `script`, `expect`, `until`, `import`. The directives `#repeat` and `#assert` reserve only their prefixed forms. `@name` and `$n` are connection syntax.

### 10. Proposal for fault handling and recovery

A short can leave `e` circulating in a latch even after contention ends. Ordinary gates propagate the fault.

- **Continue (default)** propagates and reports faults. Bound each trit's origin history and flag truncation.
- **Break on fault** pauses after publishing a snapshot with a newly faulted driver or net, including tick `-1`. Report tick, trits and origins. Resume next tick. The same trit can trigger again only after it clears.
- **Recovery** adds one stage, `|reset, data, fallback| >> recover`. Data and fallback must match widths. Scalar reset `+` selects fallback even for faulted data. `-` or `0` selects data. Reset `e` faults all trits. For `u`, propagate possible faults, preserve agreements and emit `u` elsewhere.

Remove the short first. Place recovery in the feedback path and hold reset until fallback propagates around the loop. Restarting instead preserves circuit timing.

### Appendix A. Core grammar

In this EBNF, braces repeat zero or more times, brackets indicate optional syntax, and quoted terminals are literal tokens. Ignore whitespace and `//` line comments outside quoted tokens. Use decimal unsigned integers for `uint` and §1 identifiers for `id`. Strings use double quotes and keys use single quotes around one character. Escape a delimiter or backslash with a backslash. Quoted trit vectors contain one or more trit symbols without escapes. Inside slice bounds, `::` denotes two colons.

```ebnf
file       = { definition } ;
definition = "import" string ";" | "namespace" path "{" file "}"
           | gate | block | bench | test ;
path       = id { "::" id } ;
name       = [ "::" ] path ;
known      = "+" | "-" | "0" ;
literal    = known | "u" | "e" | "z" | quotedVector ;
gate       = "gate" "(" number ")" id "{" row { row } "}" ;
row        = "(" pattern { "," pattern } ")" ">>" ( known | "z" ) ";" ;
pattern    = known | "_" ;
block      = "block" "(" port { "," port } ")" id [ instances ]
             "{" { wire | assertion } "}" ;
port       = ( "in" | "out" ) id ":" ( "?" | number ) ;
instances  = "with" "(" instance { "," instance } ")" ;
instance   = ( name | "register" "(" literal ")" ) id ;
assertion  = "#assert" "(" expr comparison expr ")" ";" ;
comparison = "==" | "!=" | "<" | "<=" | ">" | ">=" ;
parameter  = "#" id ;
number     = [ "+" | "-" ] uint | parameter | "#" "(" expr ")" ;
expr       = term { ( "+" | "-" ) term } ;
term       = factor { ( "*" | "/" ) factor } ;
factor     = uint | parameter | "(" expr ")" | ( "+" | "-" ) factor ;

wire       = chain ">>" stage { ">>" stage } ";" ;
stage      = chain | "@" id ":" widths ;
widths     = number | "(" number "," number { "," number } ")" ;
chain      = vector | "|" chain { "," chain } "|" ;
vector     = primary { slice } { "%" primary { slice } } ;
primary    = literal | name | "(" vector ")" | "$" uint
           | "@" id [ "." uint ] | id "." "in" "." member
           | id "." "out" [ "." member ]
           | "#repeat" "(" vector "," expr ")" ;
member     = uint | id ;
slice      = "[" ( number | [ number ] ":" [ number ] [ ":" [ number ] ] ) "]" ;

bench      = "bench" "(" string ")" [ instances ] "{" { input | io | wire } "}" ;
input      = "input" "(" key [ "," literal ] ")" id ";" ;
io         = "clock" "(" number "," number ")" id ";" | "output" "(" string ")" id ";" ;
test       = "test" "(" string ")" ( table | sequential ) ;
table      = name "{" case { case } "}" ;
case       = "(" values ")" ">>" "(" values ")" ";" ;
values     = literal | "|" literal { "," literal } "|" ;
sequential = "until" number [ instances ] "{" { io | wire }
             "script" "{" { event } "}" { io | wire }
             "expect" "{" { event } "}" "}" ;
event      = uint ":" id literal ";" ;
```

Name lookup distinguishes a component stage from a signal reference. A bare `@name` immediately following `>>` declares a chain, with an optional width annotation. Other occurrences reference that declaration. An incoming bundle stage acts as an adapter when it builds new members from the incoming chain, otherwise it connects corresponding destination ports. The semantic rules above restrict valid operands and arities.
