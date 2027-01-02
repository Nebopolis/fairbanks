# Reasoning library

Each topic is a folder of `design/`, which states what is known, claimed and still open as a model the fairbanks prover checks.

| Path | Holds |
|---|---|
| `design/<topic>/` | the model of one topic, whose `pub` lines are what other topics may use |
| `sources/<topic>/` | the captured evidence the model ties to, one file per capture |
| `code/<name>/` | a codebase the model ties to, as a submodule at the commit that was read, which nothing here changes |
| `pages/<topic>.md` | the explanation of the topic, which the fairbanks host writes from the model |
| `verify/<topic>/probes/` | commands that observe a live fact again |

The `reason` skill of the fairbanks plugin works in this library. Its `library map` command prints the topics, how they connect, where each claim stands and what is open.
