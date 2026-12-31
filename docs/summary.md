# fairbanks in one minute

`fairbanks` lets a person state how a program must behave in a small design, and has AI coding agents write the code from it. It is for people who want agents to do the writing and still want to know that the result keeps the rules they set.

The design is a folder of `.fair` files with the types, the state machines and the rules that must always hold. A prover checks the design against its own rules, so a wrong case shows before any code exists.

## How it works

A process called the host watches one checkout. When someone commits a change of the design, the host plans the work and gives it to agents in small pieces. They write Rust code, tests and documentation pages. The host runs the checks of the project and lands only what passes.

Each function, type, test and section stays linked to the part of the design that it comes from. A later change of the design makes the agents rewrite only what depends on it. When a person edits the code by hand, the host carries what the edit means back to the design.

The agents run inside Claude Code through a plugin, or in a program of your own that asks the host for work.

## What it depends on

The language and its prover come from [fair-lang](https://github.com/Nebopolis/fair-lang). The host needs a git repository, and each agent needs a login of its own.
