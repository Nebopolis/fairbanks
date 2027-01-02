---
name: model
description: Think a problem through in a small .fair model that shows how the parts of a system act on each other, and settle there what should hold. It investigates code and links to it, and writes none. Use for a fault, a design question, a change whose effects are not obvious, or a chain of reasoning to plan or to check, also across several codebases, to rework a design folder that checks clean and still says little, and to start a fairbanks host whose workers question a model and build on it.
hooks:
  PreToolUse:
    - matcher: "Read|Bash|Grep|Edit|Write|Agent"
      hooks:
        - type: command
          command: '"${CLAUDE_PLUGIN_ROOT}/skills/model/scripts/read-guard"'
  UserPromptSubmit:
    - hooks:
        - type: command
          command: '"${CLAUDE_PLUGIN_ROOT}/skills/model/scripts/read-guard"'
  PostToolUse:
    - matcher: "Read|Bash|Grep"
      hooks:
        - type: command
          command: '"${CLAUDE_PLUGIN_ROOT}/skills/model/scripts/read-guard"'
---

# Model

A model is something to think with. It shows the few parts that matter, what each one knows, what passes between them, and what each does when something reaches it. You put a question to it, the prover plays out every way it can go, and you learn something you did not know when you wrote it.

It is much simpler than the code. It leaves out everything that changes no answer. It is right when it goes wrong where the real thing would go wrong, and for the same reason.

It is not a description. A table of which kind of thing gets which treatment only gives back what you wrote into it, so nobody can ask it anything.

Nothing here writes code. You investigate, link what you state to the code it is about, and settle what should hold. All of it happens in a scratch space, which ships nothing. To take what you settled into the design of a project is a step of its own, which you take on purpose: where fairbanks carries the project, an edit of its design becomes code and documents by itself.

## What says something

A model speaks by what it does and by how its parts connect. A name says nothing:

- What is in the code has the code's own name, so a reader can find it.
- Anything else has an opaque name: `x1`, `e4`, `f2`. Every rule and section has one: `r1`, `s1`.

When you want to explain something in a name, the model does not show it yet. Change the parts until it does.

The agents named below, such as `fairbanks:expert`, are files in `../../agents`, seen from this skill's folder. Where your program does not start them by name, give a plain subagent the text of the file.

## Start with it

The model is where the thinking happens, so it comes before the answer. Start it from the question alone, before you read any code: who takes part, what each knows, what passes between them, and what the one who was let down counted on. Guess what you do not know. Then make the trouble happen in the model.

Leave reading the code to somebody else. The `fairbanks:expert` agent reads it for you, and you keep your mind on the model. Start it as soon as the first version of the model stands, with the problem, the path of the model and your guesses. Go on with the model while it reads. Continue the same agent each time, so that it keeps what it knows, and send it all the guesses of the moment in one message. When nothing is left to do until it answers, end your turn: its answer wakes you, and no reminder is needed. Where another agent started you, the end of your turn hands your work back, so wait with short sleeps instead. Name each as a move or a field: this part, on this event, does this.

It answers with the lines that decide the guess and with every place in the code that changes the same thing. Go through that list each time. Each place is a move of the model. Where the model has none, add it, and ask what breaks. A place you leave out needs a reason you can say.

Tie what you state to what it is about as soon as an answer settles it: `fairbanks design tie design NODE code/NAME/FILE ITEM`, with the file and the item from the answer. A name such as `f1` tells a reader nothing, so the tie is how they find the code. A machine, effect, function or record that speaks of the code and has no tie is still a guess.

You can open a few short pieces yourself. Beyond that the code stays closed to you while you have the model, or until the person you work for says something new. When you catch yourself working something out in your head, stop, and have the model work it out. A model written after you have understood everything is only a report.

## Start from the design

The repository's `design/` holds what is known of the system: what its parts do and what somebody counts on, under real names, tied to the code and checked with each change. The model is beside it, in a scratch space of its own:

```
fairbanks scratch new lost-books ~/code/library --about "Readers complain that their book is gone. The model shows why, and what the desk has to be told."
```

The command says where the space lies, which is `DIR` below. `fairbanks scratch list` lists those that are there already, so look whether one is about your question. A space is a design project and a git repository:

- `design/project.fair` has the deliverable of the model itself, `deliver.design`, which a host can question. Add a `deliver.page` when somebody wants to read the model as prose.
- `code/library` is the codebase at its landed commit, as a submodule, so whoever opens the model finds the code that you read. `design/library/library.fair` names it as a code deliverable with `ties_only = true`. That lets you tie to the code, and lets nobody write there. For a commit that has not landed, run `git fetch CHECKOUT HEAD` in `code/library`, then `git checkout FETCH_HEAD`.
- Where the codebase has a design, you can import it as it landed: `use extra.library.lending { loan, may_renew }` reads two `pub` nodes of its folder `lending`. A rule of yours over them is then proven of what the system really says. Import what your question rests on, and write anew what you want to change.

Check the model with `fairbanks check -C DIR design`.

1. **Read what the design says of your question**, before any code. `fairbanks design code_ties design FILE` names the nodes of a file.
2. **Look for the promise.** Write down what the one who was let down counted on, and look for a rule of the design that says it.
   - A rule says it, though the trouble happened: the code departs from the design there, or the design leaves out how it comes to that. Settle which first.
   - No rule says it: that is what the design will have to learn from your model.
3. **Look first where the code moved on.** `fairbanks design stale design` lists the nodes whose text or code has changed since someone last looked, with the rules that rest on each. These are guesses to settle first.
4. **Keep its rules.** Each one that speaks of your parts is a rule of your model too, in the model's own terms. An earlier trouble taught it. When your change breaks one, your change lets down somebody else: find one that keeps both. Drop a rule only when nobody counts on it any more, and never because it is in the way.

With no design in the repository, start from the question alone.

### Over several codebases

A fault or a plan often lies between two codebases: one sends what the other does not expect. Put both into one model, with both checkouts named to `fairbanks scratch new`:

- Each codebase is a folder of the model, `design/NAME/NAME.fair`, with its parts.
- What passes between them is in a folder that imports both. Each side knows only what reached it.
- Each codebase has a `fairbanks:expert` of its own, which gets the path of its checkout.
- A promise that one side makes and the other counts on is one rule of the model. In the end the design of each codebase gets its half: the one that makes it as a rule, the one that counts on it as the contract of a function the outside gives, with `via fact` and the other side's rule as its source.

## Build it

1. **Find the parts.** A part is something that acts on its own: it decides, waits, remembers, or can fail while the others go on. A person or program on the other side is a part too. Take the three to six that matter most.
2. **Give each part what it knows.** Only that, and only what changes what it does next. Two parts often know different things about the same fact, or learn it at different times. That gap is where faults live, so model both sides of it. Whoever can be let down always has fields of their own: what has reached them, and what has not. A `component reader` keeps them in a `record Reader`, held as a field of the machine's record. They change only on an event that the part itself sends, because it learns a thing when it takes it in, and not when someone else sends it. What is done to a part is no field of it: a rule reads that from the step.
3. **Connect them.** What one part sends is what another takes in. Sending and taking in are two events, and anything can happen between them. Follow each thing all the way to the one who needs it, through every hand it passes. Each hand-over is its own pair of events. Go on past the first part that answers. When a part gives up, passes something on or falls back to another, that other one is a part too, and what it does with half an answer decides what the one who asked gets in the end.
4. **Give each part its moves:** in this state, on this event, it does this. Work values out from what the part knows, and never write an answer down. A guard reads only what that part itself knows. When the right move needs something only another part knows, the change you are looking for is how it gets told.
5. **Keep what is so apart from what is said.** A part seldom sees another one. It has a report of it: a status somebody reads out, a count, a list, a clock, a flag another part keeps. The report is a part's own event and says what that part believes. Let it say anything at any time, also the opposite of what is so, and the opposite of what it said last. Keep what is so in one field and what was last said in another. A move that decides on a report reads only the second, and a promise speaks of the first. When a move of yours is set off by the thing itself, look in the code for what it is really set off by.
6. **Show what grows.** Where the size of an input matters, keep the size as a number, and work out from it how much is done, held or waited for.
7. **Say what each part counts on.** Write this first, from the question alone, before you know how the code works. Such a rule speaks only of what that part knows and of what is done to it. It never mentions what the part cannot see, such as another's queue, flag or count, because nobody can count on that. Beside it, say what the others count on from that part.

## Think with it

Do this from the first machine on, and let the answers shape the model and tell you what to read next:

- **Ask what breaks.** Run the check. A step that breaks a rule is a story: who knew what, what happened, who was let down. Follow it. Either the parts are wrong, or you have found something.
- **Change one thing** and see what else changes: an event comes late, comes twice, never comes. A part stops. A number is ten times larger.
- **Take a part away.** When no answer changes, it did not belong. Leave it out.
- **When every rule holds, you are not done.** Look for the hand-over you left out and the part that has no fields yet, add it, and ask again.
- **When nothing ever surprises you,** the model holds only what you already thought. Look for what two parts could know differently, and add that.

A rule that breaks for a real reason is the most useful thing in the model. Every rule is `must`. A rule graded down breaks and tells nobody, so `model-check` refuses it, and it refuses `via fact` on a rule: trust in the outside belongs in the contract of the function the outside gives. Someone counts on what it says, and the change you settle has to keep it.

## A small one

A library keeps a book for a reader for three nights and writes to say so. Readers complain that their book is gone. The desk counts nights from the day it wrote. The reader counts on the book from the day the letter comes.

```
# fair
use std.observed { outside }
enum shelf = kept | free
enum event = letter | night | pickup
record Reader { x1: bool }
record Desk { shelf: shelf, nights: int, reader: Reader } where 0 ≤ nights
component clock
  via outside
component reader
  via outside
component desk
  var d: Desk
  machine m1 over d.shelf on event initial kept terminal free otherwise stay
    kept on letter → stay do f1
    kept on night
      | d.nights < 3 → stay do f2
      | else → free
    kept on pickup when d.reader.x1 → free
    via rests { at = { kept } }
    rule r1 must then d.shelf = kept ∧ d.shelf' = free ⇒ d.reader.x1
  effect f1 writes d.reader.x1
    rule q1 must then d.reader.x1' := true
  effect f2 writes d.nights
    rule q2 must then d.nights' := d.nights + 1
flow clock → desk { event.night }
flow reader → desk { event.letter, event.pickup }
```

The desk knows `shelf` and `nights`. The reader knows one thing, whether the letter came, and keeps it in a record of their own, `Reader`. It changes only on an event that the reader sends, `letter`, and any number of nights can pass before that. `r1` is what the reader counts on: the book goes only once they know of it. The check answers with the way it goes wrong: a fourth `night` with `x1` false frees the shelf. `via rests` says that a book may stay `kept` for good. Without it the check also asks how each run comes to an end.

`x1` cannot go into the desk's guard, since the desk does not know it. So the change is in what the desk gets told. The reader signs for the letter and the slip goes back: on `letter` the desk remembers it in a field `x2`, and on `night` it first asks `¬ d.x2 → stay`. A rule `d.x2 ⇔ d.reader.x1` says that what the desk remembers is true of the reader. The check then passes. The other side needs its rule too: once the reader knows and three nights have passed, the shelf is freed, or the desk could keep every book for ever.

Had the desk's own event set `x1`, the reader would know at the moment of writing, the first version would pass, and nobody would find out.

## When the promise breaks

Once you have read the code, you will know why the code does what it does, and the promise will break. That is the moment the model is for. You will want to add the code's reason to the rule: only while it is still running, only when it was not sent yet. Then the rule holds, and the fault is gone from the model and still in the code. Leave the promise as it was. Change the parts. The same goes for a case you would list as one you are unsure of: when somebody is let down in it, it is a promise that breaks, and the change is not settled yet.

"It cannot tell the two apart" is never the end. It says what is missing: something to remember, somebody who has to say so, or an answer that differs the first time and the next time. Put each of these into the model and ask again. Two rules that seem to forbid each other often both hold over two steps, though not over one.

## Settle the change there

Change the parts, not the rules: what a part remembers, what it is told, or what it does on an event. Run the check until no rule breaks. When two rules pull against each other, look for the change that keeps both, such as one more thing to remember, or a different answer the second time.

Then draw the line. Sort the ways to the trouble that the model found by their cause. Those that one change to one cause takes away belong to this change, also when nobody reported them. A way with another cause is a problem of its own, however near it lies. Leave it out, and put it at the top of your report with who is let down by it, so that it can be settled by itself. A change grows by one good reason at a time, and each costs whoever has to read it, test it and live with it.

What you have then is a plan: each move that changes, the lines that the expert named for it, and each way to the trouble, since each becomes a test. Show it to the expert once more. It names the places on its lists that the plan leaves as they are, and where the code works differently from the model. There the model was wrong: change it, and look at what else that changes.

## Check the model before you trust it

A passing check says that the model does not contradict itself. It does not say that the model is any good. Do these three before you settle a change with it, and again after you change it:

1. `scripts/model-check DIR REPOSITORY`, in this skill's folder, where `DIR/design` holds the model: names that explain, tables that only give back an answer, rules that keep quiet when they break, parts that learn a thing at the moment someone else sends it, moves that decide on what only another part knows, parts that take one thing in, or stop waiting for it, on two events, promises that read what a part knows after the step, promises with the code's own exceptions in them, and whatever the prover still finds. When it fails, neither the model nor the change is settled.
2. Once the check passes, `fairbanks design poke DIR/design` makes each small change in turn and lists those that no rule or type notices. Name a node after it to ask about that node alone. Each is one of two things. Either somebody counts on that move and the model does not say so, and you add the rule. Or nobody does, and the line goes. Very often the missing rule is the other side of the one you have: you said who must be left alone, and not who must be caught.
3. **Have it questioned.** Give the `fairbanks:questioner` agent the question you started from and the path of the model, and nothing else. It asks what the model cannot answer. Put each of its questions to the model. Where the model has no answer, it is missing a part, a hand-over or a field: add it. A questioner always has one more question. Stop when the answers of a round change no move and no promise.

The model you settle the change with is seldom the one you had questioned first. Once you have read the code and the change holds, have that model questioned by a new `fairbanks:questioner`, and only then give it to the design. Tell it in one line each which parts of the code take over from which, so that it can see which of them the model leaves out.

## Have a host question it and build on it

A fairbanks host has workers of its own question a design, change it for what they find, and question it again. Any agent can start one, and the agent that starts it takes it to its end: nobody has to be asked first or be there. Use it for a design that is the result itself, such as that of something not built yet, where you have no `fairbanks:questioner`, or when somebody asks for it. The workers do not know what you think. They see the design, what you say it is for, and the files beside it.

1. **Give it what the workers need to see.** The host works on `DIR`, your scratch space, and no deliverable there ships anything, so nothing it does reaches the code. A worker sees nothing outside `DIR`. Of a tied item it sees the file, the name and the signature, and not the text. Put what says how things really are into `DIR/sources`, such as the code files that matter, a log or a page of notes.
2. **Say what it is for**, in `DIR/design/project.fair`:

   ```
   # fair 1.0
   via deliver.design {
     path = "..",
     about = "A library keeps a book for a reader for three nights. Readers complain that their book is gone. The model shows why, and what the desk has to be told. How the desk works now is in sources/desk.py. Names such as x1 are opaque on purpose."
   }
   ```

   Name whom it is for, what it leaves out on purpose, how large it may be, and the sources. The workers judge by this what matters and what the design can do without.
3. **Commit it.** Run `fairbanks design fmt design`, then `git add -A && git commit -m "The first model"`. The check may still find something. The host takes that up too.
4. **Start the host.** Call the fairbanks tool `start` with `job` as the path of `DIR` and no `mode`. Without the tools, run `headhouse fairbanks ensure DIR`.
5. **Ask for the work.** Call `run` with `job` and one of these in `layers`:
   - `critique`: two workers question the design and change nothing. What they find stays open.
   - `build_on`: a worker changes the design for what is open, and new workers question what came of it. It ends when they find nothing, or after two changes.
6. **See what came of it.** A round takes some minutes. Where headhouse runs the host, end your turn after `run`: it sends your session a message once the host has nothing more to do without you. An agent that another one started gets no such message, and asks `status` from time to time. `status` says where the host stands: nothing runs any more when it is `settled` or `owing`. Each round is a commit, and `show` with the id `rows` gives what is open. Read each change as you would read a colleague's. Where it is wrong, correct the design and commit: the host goes on from your commit.
7. **Settle the choices it leaves.** A finding of kind `major` is a choice that the workers left to you, and a question of the host is for you too, with `answer`. Take the answer from what you were asked to do, the sources and what the one who was let down counts on. When two answers fit equally well, take the one that is easiest to change later. Write it into the design where the hole `?` is, and commit. The host then offers to close the finding, with `decide`, which takes your reason. Ask for `build_on` again when the answer changes much. Leave a choice open only when a person kept it for themselves, or when it cannot be undone once it is built.
8. **End it** with `finish`. The commits stay on the branch. Say in your report what you chose and why, so that somebody who sees it differently can say so.

What the host finds is no proof. Run the three checks above on what it leaves.

### A host on the project's own design

A host on a project that fairbanks carries works on all its deliverables: it takes each edit of the design to the code, the tests and the documents. That is how such a project is worked on, and a model beside it helps you see what is going on and what an edit should say. Starting that host is no part of thinking, though, so start it for the work and not for a question.

`start` takes `deliverables`, which limits a host to those you name. Use it to have a project's own design questioned or extended while its code waits, on a branch of that project: `deliverables = ["design"]`. Without the tools, run `headhouse fairbanks ensure CHECKOUT --deliverables design`. The job keeps this choice until `finish`, also when a later start names none. What it leaves out is still there and still owed, so once you have finished it, a host without the limit takes that up from the same branch. Use it also in a project whose code no host should write yet.

The project's design must declare that it is questioned and built on. When nothing in it does, `start` refuses the word `design` and names the deliverables that the design has. Add this at the top of `design/project.fair` on that branch:

```
via deliver.design {
  path = "..",
  about = "How the service takes, keeps and answers requests, for whoever changes it."
}
```

Write `about` for this project, since each worker is told it. Then run `fairbanks design fmt design`, which gives the line its row in `design/meta/ids.tsv`, and commit both files before you start the host.

## Finished

A model is finished when it shows the trouble, every other way to the same trouble, and a change after which none of them happens, and when the three checks leave nothing open. Keep it small enough to hold in mind: a few machines on one or two pages.

## Give the design what you learned

The next one who has a question here starts from the design, so what the model taught belongs there. This is also how a change reaches the code: where fairbanks carries the project, its host writes what follows from your edit. So take this step on purpose, when your work is to change the system or to record how it is. When you were asked a question, answer it, say where the scratch space lies and what would go into the design, and stop there.

`fairbanks scratch promote NODE… -C DIR --into CHECKOUT --file FILE` takes nodes of the space into the project's design as they stand, with their ties. Name with each node those of the space that it names. It first says what it would add, what the check would find and which outputs would follow, and changes nothing until you add `--write`. Use it for what you wrote under real names and in the design's own terms. What you wrote to think with, such as `x1` and `f2`, you state anew:

1. **Take each promise of the model** and find what the design says of it. Where a rule says it already, nothing is to be done. A design that says a thing twice has to be changed twice.
2. **State what is missing where it belongs:** in the folder that owns the parts, on the function or machine that is there, under names that a reader of the code knows. Add a machine only where the design has none for what the model showed over several steps.
3. **Correct what your change makes untrue.** The rules and moves of the design say what should hold from now on, also where the code does not do it yet.
4. **Tie each node** to the code it is about with `fairbanks design tie`, where that code exists. Confirm by name each node that you compared with its code and that says what it does. Leave a node unconfirmed where the code has to change first. `fairbanks design stale` then lists a node that you changed and counts one that is new, so the next reader sees that the design is ahead of the code.
5. **Check it** with `fairbanks check design`, and run `fairbanks design poke design --changed`: each line it lists needs a rule, or goes.
6. **Commit it** on a branch of its own. Your part ends here. What comes next depends on who writes that code:
   - Where fairbanks carries it, the project's own host takes the design to the code, with the tests, and lands it: see the `work-subagents` skill. Each way to the trouble that the model found is a rule by now, so its test follows from the design.
   - Where people or agents write it by hand, its deliverable is `ties_only` and no host writes there. Your report then lists the plan for whoever does: each move that changes, with its lines and what has to come first. Do not start a full host to get it done. Its first run takes code that it finds as what the design says, and what is missing is then nobody's work. Where you were asked to write that code too, give the plan to the `fairbanks:builder` agent. The code stays closed to the session that did the thinking until that agent is at work.
7. **Say what changed.** Name in your report what the design says now that it did not say before, and where the code does not do it yet. Remove the scratch space when the design has all it taught. Keep one that speaks of several codebases when others will ask it again.

A repository with no design gets one from this: a folder named after the subject, with only what you learned, and `ties_only` on its code until its owner wants a host to write there.

### When the change is written

A model holds the promises you thought of. A promise that is wrong, or that nobody wrote down, passes every check there is. When somebody asks you whether the written change is right, give the `fairbanks:breaker` agent the problem in the words of whoever reported it, and the diff. Say nothing of the model or of your reasons. Each finding that holds is something the model lacked, so it goes into the design in the same way.

## Rework a design that exists

A design can check clean and still say little. Its rules repeat the lines they read, and only somebody who knows the code can follow it. Rework one folder at a time, on a branch that no host works on. The code stays as it is.

Count the folder's lines and rules before you change anything, and run `fairbanks design poke design FOLDER`, which lists the small changes that no rule notices. Keep both: they are what you compare with at the end. A rework makes a folder smaller. Readers name what is missing, so a rework that only answers them makes it grow. When your text is not clearly shorter than the old one, you are editing the old one, or the old one said nothing of a whole part of the thing.

Write new files. Take the old ones as a list of facts, and go through that list when the new text stands: each fact is in it, follows from it, or is dropped for a reason. Give a folder that already reads well to the readers below first, and change only what they find.

1. **Write the story first**, before you read the folder again: who takes part, what each knows, what is promised, what is taken on trust. It is one small machine with types of its own, and it imports nothing of the folder. What an operation does to one thing is a function there that the folder uses too, so the two cannot drift apart. Where an operation is a step of a machine, state both by one function: what it answered, and what the thing says before and after. `via step_of` alone holds the operation's answer to nothing.
2. **Go down one layer at a time.** `fairbanks design walk design FOLDER` prints the layers. Give each operation one function that decides for one thing, with a body wherever the answer can be worked out. A function with no body promises all that somebody could get wrong. These make a text short and keep it exact:
   - An operation says what it leaves: `self.rows' := laid(self.rows, new, keys)`. A second function that tests whether a result is right says everything twice.
   - Two operations that decide the same thing call one function for it.
   - A reader is the inverse of the writer: `self = row ⇔ says(cells, row)`. Say how a thing is written once.
   - A law over a whole list is stated of the step that takes one element, under the function that takes them all.
   - A record holds what is true of the thing. What a program keeps to be quick, such as an index or a line number, is not in it.
3. **Take the records of the folder that owns them.** A copy of another folder's fields is tied to nothing.
4. **State each trust once**, as the contract of a function the outside gives, with `via fact` and a source a reader can check. Name whose word it is. Try each on the real thing with a test you throw away, odd cases included: a trust that is false makes every rule on it worth nothing, and the check cannot tell.
5. **Cut what repeats.** A rule says what follows from several definitions together. One that gives back a case of one definition goes, and its test is tied to the definition. Export the operations and what another folder may count on, and nothing of how it is done.
6. **Keep the ties with each edit.** `fairbanks design same design` names the code that lost its last tie. `ties.misnamed` names the reasons of tests that speak of a statement you renamed. A tie stands where a change of one side means a look at the other.
7. **When a rule takes minutes**, it unfolds more than it speaks of. State it of the function that decides, with what that function looks up as its parameters.

Then have it read by fresh agents at the same time. Each gets the paths it may read, the one question, and nothing of what you think:

| Reader | Gets | Is asked |
|---|---|---|
| Blind | the copy that `fairbanks design blind design OUT` writes | What is this for, who takes part, what is promised and trusted? What did you have to guess, and in which order did it make sense? |
| `fairbanks:questioner` | the design, and in three sentences who uses the thing | Who can be let down, by what comes late, twice or never? |
| Lazy builder | the design | Write the laziest wrong implementation that every contract and rule accepts. Which rule only repeats a line? |
| Comparer | the design and its tied code | Which statement is false of the code? For each: the input, what the design says, what the code does. What does the code promise that no node says? |
| Tie | one part of the folder and its ties | Which tie gives no reason to look? |

Check each finding yourself before you act on it. Then it goes one of four ways, and you write down which:

- The design is wrong or lets something wrong through: change it.
- The code is wrong: show it with a test you throw away, and file it. Do not make the design fit.
- The code made a choice that nobody stated: settle what it should be, state that, and name it in your report.
- It stays as it is, with the reason.

The comparer matters most after a rewrite. A shorter text that checks clean can still say what the code does not do, and nothing else notices. Where the design says on purpose what the code does not do yet, give the comparer those statements, so that it looks for the others.

Findings that repeat have one cause. Look for that. Run `fairbanks design poke design FOLDER` after the round, and give the next round to new readers. An unnoticed change of a definition is no fault by itself: where the design makes a choice, such as a limit or a word in a file, only the code can contradict it, and its tie and its test hold it. Look at the unnoticed changes in what an algorithm decides. The folder is finished when a round finds no false statement but those you mean the code to meet, and lets no wrong program in, and what is left is a choice you can give a reason for.

A folder that has been through this stays so when each later edit answers for itself. Before an edit of a design lands, run `fairbanks design poke design --changed`. It tries only what the edit can have left unnoticed since your branch forked, and lists what went noticed before. For each line it lists, add the rule that is missing, or say why nobody counts on it.

# The language

Use this for ordinary work: enums, records, functions, consts, rules, imports, holes, ties, small machines and effects. Open `LANGUAGE.md` of the `fair-compact` skill only for what section 7 names. Where the manual and the checker differ, the checker is right.

## 1. Project, files, commands

```
design/
  project.fair       line 1 is `# fair 1.0`
  desk/desk.fair     line 1 is `# fair`; the folder `desk` is a module
  meta/ids.tsv       one row per node, written by fmt, never by hand
```

```
fairbanks design fmt design                 # store each file in its one spelling, give new nodes ids
fairbanks check design                      # check; run from the folder that holds design/, or add -C DIR before `design`
fairbanks check --cut design desk           # findings for one folder or node, shortened
fairbanks design open design                # list holes and undecided goals
fairbanks design explain design desk.RULE   # holds, breaks with values, or why not asked
fairbanks design reference grammar          # also `kinds` (every finding code) and `std.core`, `std.num`, ...
```

- **Run `fmt` after you add or rename any node, then check.** Otherwise the check reports `names.no_row`.
- `fmt` writes nothing while any file does not parse. Fix `parse.*` first; the `no_row` errors then go with the next `fmt`.
- A check fails on an error or a warning (exit 1). A `gap` fails nothing.
- If the binary says `protocol version ... does not match`, unset `FAIRBANKS_PLUGIN_PROTOCOL` and `FAIRBANKS_PLUGIN_LAUNCHER`.

Lines: indent by 2 spaces. A rule indented under a `fn`, `effect` or `machine` belongs to it. There is no prose: no comments, and no `intent`, `why`, `clarify`, `asks` or `⟦name⟧`. `section NAME` only groups the lines after it. A name is bare inside its folder.

## 2. Forms

### Types, records, consts, functions, rules

```
# fair
section loans
pub enum copy_state = shelved | lent | held | lost
  subset out = lent | lost
enum notice = none_sent | reminder { days_late: int } | bill { owed: int }
type renewals = int where 0 ≤ self ∧ self ≤ 2
record loan { title: text, state: copy_state, renewed: renewals = 0, days_late: int }
const fee_per_day: int = 25
const fee_cap: int = 500
fn fee(days: int) → int
  | _ when days ≤ 0 → 0
  | _ when days × fee_per_day ≥ fee_cap → fee_cap
  | _ → days × fee_per_day
  rule fee_never_above_cap must then result ≤ fee_cap
  rule fee_never_negative should then result ≥ 0
fn notice_for(l: loan) → notice
  | _ when l.days_late ≤ 0 → none_sent
  | _ when l.days_late < 14 → reminder { days_late = l.days_late }
  | _ → bill { owed = fee(l.days_late) }
fn owed(n: notice) → int
  | none_sent → 0
  | reminder { etc } → 0
  | bill { @owed } → owed
fn may_renew(l: loan) → bool = l.state = lent ∧ l.renewed < 2 ∧ l.days_late ≤ 0
rule a_late_loan_is_not_renewed must then ∀ l ∈ loan · l.days_late > 0 ⇒ ¬ may_renew(l)
rule lost_counts_as_out should then ∃ s ∈ copy_state · s ∈ copy_state.out ∧ s ≠ lent
```

- A function with several parameters takes one pattern per parameter in each case: `| adult, _ → ...`. Cases read top to bottom and must cover every value.
- Under a function, a rule reads its parameters and `result`.
- Grades: a broken `must` is an error, a broken `should` is a warning, and `may` states one of several outcomes of a call with `:=` or `:∈` under an effect, a writing definition, or an op.
- `then` is always an expression.
- A rule that speaks directly of a function with no body is part of what that function is, so nothing proves it. Every other rule is a claim, which the check proves.
- `pub` exports a node to other folders.
- A function with no body is stated by the set its result is in: `fn fee(days: int) → int ∈ int where self ≥ 0`.

### Record spread and update, optionals, `is`, `match`

```
record item { title: text, copies: int = 1 }
record dvd { ...item, minutes: int }
record loan { what: item, days_late: int? }
enum hold = waiting { place: int } | ready
const film: dvd = dvd { title = "Tide", minutes = 90 }
fn one_more(i: item) → item = item { ...i, copies = i.copies + 1 }
fn is_overdue(l: loan) → bool = l.days_late ≠ none ∧ l.days_late > 0
fn first_in_line(h: hold) → bool = h is waiting { @place } ∧ place = 1
fn label(n: int) → text = (match n | 1 → "one" | _ → "many") ++ " waiting"
```

There is no `if`. Choose with cases or with `match`. A record invariant follows the braces: `record shelf { held: int, most: int } where 0 ≤ held ∧ held ≤ most`.

### Quantifiers, lists, sets

```
enum shelf = fiction | history | children
const open_shelves: set[shelf] = { fiction, history }
const all_shelves: list[shelf] = [fiction, history, children]
const max_books: int = 3
const sample_fines: list[int] = [50, 0, 25]
fn fines_total(fines: list[int]) → int = sum f ∈ fines where f > 0 · f
fn late_count(days: list[int]) → int = count d ∈ days where d > 0 · d > 0
fn doubled(days: list[int]) → list[int] = each d ∈ days · d × 2
fn is_open(s: shelf) → bool = s ∈ open_shelves
rule every_shelf_is_listed must then ∀ s ∈ shelf · s ∈ all_shelves
rule some_shelf_is_closed must then ∃ s ∈ shelf · s ∉ open_shelves
rule two_shelves_open must then length(open_shelves) = 2
rule small_counts must then ∀ n ∈ 0 .. max_books · n ≤ max_books
rule sample_total must then fines_total(sample_fines) = 75
```

- Two names over one set: `∀ a, b ∈ S · P`. Over two sets, nest: `∀ a ∈ S · ∀ b ∈ T · P`.
- A binder body runs to the end of the line. Compare a count or sum like this: `(count d ∈ days · d > 0) = 1`.
- The empty set is `{}`. `∅` does not parse. A list or set takes no trailing comma.
- `/` gives a ratio. For an int, `use std.num { floor }` and write `floor(a / 2)`.

### Imports

```
# fair                      (design/money/money.fair)
pub type cents = int where 0 ≤ self
pub const fee_cap: cents = 500
pub fn capped(amount: cents) → cents
  | _ when amount > fee_cap → fee_cap
  | _ → amount
```

```
# fair                      (design/desk/desk.fair)
use money { capped, cents, fee_cap }
fn bill(days: cents) → cents = capped(days × 25)
  rule bill_is_within must then result ≤ fee_cap
```

Only `pub` nodes are visible. Imports form no cycle. `std.core` is always in scope. Other std modules need `use`: `use std.num { floor }`, or `use std.num` and then `num.floor`.

### Holes

```
use std.num { floor }
enum rounding = up | down
const hour_fee: int = 200
const grace: int = ? ∈ 0 .. 15 interim 10
const round_way: rounding = ? interim up
const max_hours: int = ? where result ≥ 1
fn hours(minutes: int) → int
  | _ when minutes ≤ grace → 0
  | _ → (match round_way | up → floor((minutes + 59) / 60) | down → floor(minutes / 60))
fn charge(minutes: int) → int = hours(minutes) × hour_fee
rule short_stay_is_free must then ∀ m ∈ 0 .. 15 · m ≤ grace ⇒ charge(m) = 0
rule some_stay_fits must then max_hours × hour_fee ≥ hour_fee
```

A rule must hold for **every** value a hole admits. `interim` names what the code does today and does not narrow the check. `? ∈ S` needs an `interim`. A hole must be read by some rule or function. A hole has no question text. `design open` lists them:

```
hole meter.grace meter/meter.fair:5 ?; 2 nodes rest on it, 1 of them must rules
```

### Ties

A tie links a node to a code file of a deliverable. `project.fair` declares it:

```
# fair 1.0
via deliver.code { path = "..", ties_only = true }
```

`path` is from `design/`. Once a node has its id, tie it with the command, which writes the row and records the item as it stands:

```
fairbanks design tie design desk.fee_per_day jobs:src/fees.rs FEE_PER_DAY --role carries
fairbanks design ties design desk.fee_per_day         # a node's rows
fairbanks design code_ties design jobs:src/fees.rs    # the nodes tied to a file
fairbanks design untie design desk.fee_per_day jobs:src/fees.rs FEE_PER_DAY   # by its id, where the node is gone
fairbanks design stale design                         # nodes whose text or code changed since they were compared
fairbanks design confirm design desk.fee_per_day      # you looked, and it still holds
```

The role is `carries`, which it is without `--role`, `places` or `tests`. `jobs:` names a deliverable that a folder's own file declares. The path as it lies beside `design/`, such as `code/jobs/src/fees.rs`, works for every one. No check compares what the node does with the code. A machine is named by its component and its own name, as in `desk.desk.m1`.

### Machine with an effect

```
# fair
use std.observed { outside }
enum bay_state = free | paid | expired
enum bay_event = coin | timeout | leave
record bay { state: bay_state, taken: int } where 0 ≤ taken
component driver
  via outside
component meter
  var own: bay
  machine bay_life over own.state on bay_event initial free otherwise stay
    free on coin → paid do take_coin
    paid on timeout → expired
    paid, expired on leave → free
    expired on coin → paid do take_coin
    rule a_paid_bay_has_a_coin must then state = paid ⇒ taken > 0
  effect take_coin writes own.taken
    rule r_one_more must then own.taken' := own.taken + 1
flow driver → meter { bay_event.coin, bay_event.timeout, bay_event.leave }
```

- `x'` is the value after the step. An effect writes only what its `writes` lists.
- An effect's rules apply where a step calls it (`do`). Its `when` narrows the rule.
- Without the flow from an outside component, each transition is `composition.unreached`.
- A `var` may not share its record's name.
- An event is no bool, so `¬ event.leave` is refused. Name the others: `must when bay_event.coin ∨ bay_event.timeout then ...`.
- A rule on an op, `must when Desk.Return`, is not asked of a step that refuses the op. Promise what must not be refused on the function that the guard calls.
- A state that nothing leaves is `terminal`. `via rests` is for one that may stay though something can still leave it.
- Drop `do take_coin` from the first transition and the check answers:

```
error[steps.breaks] bay/bay.fair:15 bay.meter.bay_life.a_paid_bay_has_a_coin: step bay.bay_state.free on bay.bay_event.coin → bay.bay_state.paid of bay.meter.bay_life breaks bay.meter.bay_life.a_paid_bay_has_a_coin when bay.bay.state of bay.meter.own = bay.bay_state.free, bay.bay.state of bay.meter.own' = bay.bay_state.paid, bay.bay.taken of bay.meter.own = 0, bay.bay.taken of bay.meter.own' = 0
```

## 3. Reserved words

`opaque use section record enum subset type unit const var fn effect machine rule interface op provides component flow given via of refines over on initial terminal otherwise for each count sum min max by desc where when then do gives or undo unwind reads writes must should may exit stay refuse stream match is else interim true false none once until before`

Spell a clashing name between backticks everywhere you use it: ``const `before`: int = 1``, ``rule r must then `before` ≥ 0``. A record field may be a keyword without them when you declare it and read it after a dot: `l.count`.

`std.core` names are also taken for your nodes: `names.clash` for a node such as `member`, `access`, `condition`, `ratio`, `lookup`, and `names.ambiguous` for a variant such as `first`, `last`, `nth`.

## 4. Errors and fixes

| Finding | Cause | Fix |
|---|---|---|
| `names.no_row` | node added or renamed since `fmt` | run `design fmt` |
| `names.row_ambiguous` | several changed nodes could own one old row, and a file such as `meta/ties.tsv` names it | `design settle` the node with its row, or with `fresh` |
| `names.unresolved` "names nothing in scope" | typo, missing `use`, std function (`floor`, `contains`) without `use` | add `use money { fee }` or `use std.strings { contains }` |
| `names.private` | used from another folder without `pub`, or a `pub` node names a private type | mark it `pub` |
| `names.ambiguous` | a variant is in two enums, or is also a folder or std name | write `enum.variant`, or rename |
| `names.twice` | one name declared twice in a folder | rename one |
| `parse.syntax` "`X` is a keyword" | keyword as a name | backticks or rename |
| `parse.syntax` "the line ends before it reads whole" (then often "where `given` or `via` reads" on the next line) | a line broken with no open bracket | see below |
| `parse.syntax` "where `}` reads" at `\|` | `{ a \| b }` | a set takes commas: `{ a, b }` |
| `parse.syntax` "a line with case lines under it ends here" | `=` before `\|` case lines, or `= match x` with cases below | `fn f(x: k) → int` then cases; or `(match x` … `)` |
| `parse.syntax` at `∀`, `∃` | binder after `∧`, `⇒`, `¬`, `when` or a case `→` | parenthesize: `p ⇒ (∀ x ∈ S · q)`, `¬ (∃ ...)` |
| `parse.syntax` at `match` | `match` as a case value | `→ (match a \| up → 1 \| down → 2)` |
| `parse.syntax` "these two operators do not mix" | `∧` and `∨` in one row | parenthesize |
| `types.arity` "a case matches 2 values here, and this one has 1 patterns" | one pattern for two parameters | `\| _, _ when ...` |
| `types.recursion` | recursion on `n - 1` or `drop(xs, 1)` | recurse on a part taken by a pattern or field: `[@h, ...@t]` then `f(t)`; `link { @next }` then `f(next)`; `sum t ∈ s.inner · f(t)`. For int ranges use `sum`, `count` or `each` over `0 .. n` |
| `types.mismatch` "this is a ratio" | `/` where int is asked | `floor`, `round` or `ceil` from `std.num` |
| `types.mismatch` "a bool is asked here" in a `when` | `¬` before an event | name the other events, joined with `∨` |
| `parse.syntax` "a unit that is a keyword's word" | `15min`, since `min` is a keyword | `900s` |
| `types.template` | `{` or `${x}` in a text | write `{{` and `}}`; a lone `$` is fine |
| `matches.uncovered` / `matches.shadowed` | a value with no case / a case nothing reaches | add or remove the case |
| `shapes.prose_comment` | any `#` line or tail except the header | delete it |
| `shapes.literal_rule` | rule over literal calls only, `f([1, 2]) = 3` | quantify, or put the input in a const |
| `shapes.degenerate_fn` | a function that gives one constant, or ignores a parameter | model the real choice |
| `shapes.bool_table` | a non-`pub` function of 3 or more bools | take an enum or record |
| `shapes.tautology` | a rule that cannot be false | state a real claim |
| `shapes.unused_hole`, `open.interim` | hole nothing reads / `? ∈ S` with no `interim` | read it / add `interim` |

**Continuing a line.** A line goes on only while `(`, `[` or `{` is open. Continuation lines are indented more than the first.

```
rule r must then (
  a ≥ 0
    ∧ a ≤ 2
)
```

A trailing `∧`, `→`, `=` or `·`, or a next line that starts with an operator, does not continue a line. Lines under a node (`rule`, cases) start after its last bracket closes.

## 5. Undecided rules

An undecided rule is a warning, so the check fails. `design explain` shows the reason.

| Message | Cause | Change |
|---|---|---|
| `not asked, as it rests on an error` | an earlier error | fix that error |
| `the solver found values that break it, and evaluation with them shows it holds` | evaluation cannot list a type: `∃` or `count` over `int`, `ratio`, `text`, a record, a list or set type; some `∀` with `∃` inside | draw from what is listed: `∃ n ∈ 0 .. 100 · ...`, or `const samples: list[loan] = [...]` and `∃ l ∈ samples`. Enums and declared consts are listed |
| the same, on steps and rules that have nothing to do with each other, in a folder with a machine | a function with no body and no `∈`, which may then read every place, so each machine holds every rule that reads it | say that it depends on its parameters alone: `fn open_at(p: paths.path) → bool ∈ bool` |
| `a number out of the range the check computes` | a huge range, such as `∀ x ∈ 0 .. 3000000 · x × x ≥ x`, or a range that ends at a hole up to 100000 | shrink the range or the hole's bounds |
| `the limit on members a set is given by name` | a set with too many possible members, `? where result ⊆ 0 .. 100000` | bound it tightly, `⊆ 0 .. 5` |
| `types.undecided ... a product of two unknowns` | `days × rate(x) ≥ cap` under a refined result | multiply by a constant in each case: `\| adult, _ → days × 20` |

A check that runs for minutes is usually a nested quantifier over thousands of members, or a recursion that calls itself twice. Shrink the input.

`design explain` answers `given` for a rule that speaks directly of a function with no body. It rests on your word, and the check asks only whether it conflicts with the rest of the model. `error[steps.stated_undecided]` means it did not find out: say less in the rule, or narrow what the function can give.

## 6. Complete example

`design/project.fair` holds `# fair 1.0`. This is `design/desk/desk.fair`:

```
# fair
section money
type pence = int where 0 ≤ self
const fee_cap: pence = 300
const grace_days: int = ? ∈ 0 .. 3 interim 1

section readers
enum reader = adult | child | staff
  subset charged = adult | child
enum standing = clear | owing { amount: pence } | blocked
record loan { borrower: reader, days_late: int }

section fees
fn charge(r: reader, days: int) → int
  | adult, _ → days × 20
  | child, _ → days × 10
  | staff, _ → 0

fn fine(r: reader, days: int) → pence
  | _, _ when days ≤ grace_days → 0
  | _, _ when charge(r, days) ≥ fee_cap → fee_cap
  | _, _ → charge(r, days)
  rule fine_never_above_cap must then result ≤ fee_cap

fn standing_of(l: loan) → standing
  | _ when fine(l.borrower, l.days_late) = 0 → clear
  | _ when l.days_late > 60 → blocked
  | _ → owing { amount = fine(l.borrower, l.days_late) }

section promises
rule staff_never_pay must then ∀ d ∈ int · fine(staff, d) = 0
rule every_late_loan_owes must then ∀ r ∈ reader.charged · ∀ d ∈ 1 .. 90 · fine(r, d) > 0
```

`fairbanks design fmt design`, then `fairbanks check design` (outside git):

```
design: failed
error[steps.breaks] desk/desk.fair:32 desk.every_late_loan_owes: desk.every_late_loan_owes computes to false where desk.every_late_loan_owes.r = desk.reader.adult, desk.grace_days = 3, and no step writes what it reads
Read 2 .fair files.
1 errors, 0 warnings and 0 gaps. A warning fails this check, as it fails the CI's, and a gap fails nothing.
```

`fairbanks design open design`:

```
hole desk.grace_days desk/desk.fair:5 ?; 1 nodes rest on it, 0 of them must rules
```

The break is real: with 3 grace days, day 1 costs nothing. With `∀ d ∈ 4 .. 90` the check reports `design: passed`.

## 7. When to open `LANGUAGE.md`

The manual shows some forms this checker refuses: prose (`intent`, `why`, `clarify`, `asks`, `⟦ref⟧`, `{| |}`), `by test`, `by review`, `by proof`, and `∅`.

| Section | Open it for |
|---|---|
| 1. What the core has | never for ordinary work |
| 2. Projects, folders, files and lines | layout or header questions not covered above |
| 3. Identity | id rows, renames, merges |
| 4. Folder interfaces | exports, `pub opaque`, other projects under `extra.` |
| 5. Deliverables | crates, workspaces, doc pages, declared checks |
| 6. Types and values | generics, spreads, sums `∪`, interfaces as types, references `NAME[...]`, units, refinement rules in a step |
| 7. Expressions | what a test tells of a value, comparison across types, operator precedence, temporal operators |
| 8. Attributes | declaring or inheriting `via` attributes |
| 9. Templates and declared values | text templates with holes |
| 10. Functions and effects | type parameters, `do` lists, call results, ops on values, cost budgets |
| 11. Machines | `for` instances, `refuse`, ops as events, `may` transitions, `exit` |
| 12. Components, interfaces, ops and flows | services, APIs, CLI and HTTP surfaces, load |
| 13. Rules | event and op rules, `◇≤d` deadlines, model rules over the design itself |
| 14. What is not known | functions with no body, world facts, `via observed` |
| 16. Ties | evidence rows, item syntax by language |
| 17. Checks | report severities |
| 18. The toolbox and views | rename, move, resolve, render |
| 19. Hooks for std | finding a std module (files, git, locks, clocks, HTTP, CLI) |
| 20. How core changes | never for ordinary work |
