use std::collections::BTreeMap;
use std::sync::Arc;

use fair_base::{Clock, PartVersion, Tier, Versioned};
use serde::{Deserialize, Serialize};

use crate::{PlanTile, SettledTile, TaskId, TileKey};

/// An abstract worker's id, which only the schedule mints.
#[derive(
    Clone,
    Copy,
    Default,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    fair_base::Leaf,
    fair_base::Numbered,
)]
#[numbered(prefix = "s", what = "seat's id")]
pub struct SeatId(u64);

/// Where a seat stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SeatState {
    /// Legacy persisted state folded into holding on read.
    Opening(TaskId),
    /// It holds a task.
    Holding(TaskId),
    /// It holds no task and keeps its conversation.
    Idle,
}

impl SeatState {
    /// The task it holds.
    fn task(self) -> Option<TaskId> {
        match self {
            SeatState::Opening(task) | SeatState::Holding(task) => Some(task),
            SeatState::Idle => None,
        }
    }
}

/// The model a task runs on, and so the model of the seat's session that takes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Model(ModelKind);

/// Each way a task's model is chosen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ModelKind {
    /// The model the project, the run or a retry names.
    Named(fair_base::ModelName),
    /// The runtime's model of the tier.
    Tier(Tier),
    /// The runtime's default.
    Default,
}

impl Model {
    /// The model a task runs on: the one `named` names, else the runtime's model of `tier`, else the runtime's default.
    #[must_use]
    pub fn of(named: Option<&fair_base::ModelName>, tier: Option<Tier>) -> Model {
        Model(match (named, tier) {
            (Some(named), _) => ModelKind::Named(named.clone()),
            (None, Some(tier)) => ModelKind::Tier(tier),
            (None, None) => ModelKind::Default,
        })
    }

    /// The model's name given `tiers`, which resolves a tier for the runtime in use; none for the runtime's default.
    #[must_use]
    pub fn name(
        &self,
        tiers: impl FnOnce(Tier) -> Option<fair_base::ModelName>,
    ) -> Option<fair_base::ModelName> {
        match &self.0 {
            ModelKind::Named(name) => Some(name.clone()),
            ModelKind::Tier(tier) => tiers(*tier),
            ModelKind::Default => None,
        }
    }
}

/// One abstract worker: the tile it works, the model of the task it last took, and where it stands.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat {
    /// The tile it works.
    pub tile: TileKey,
    /// The model of the last task it took, which its session runs on; none in a seat saved before seats kept it.
    #[serde(default)]
    model: Option<Model>,
    /// Where it stands.
    state: SeatState,
}

impl Seat {
    /// The task this seat holds or opens for.
    #[must_use]
    pub fn task(&self) -> Option<TaskId> {
        self.state.task()
    }
}

/// How much room the machine gives workers. A seat that opens takes room from the moment the schedule names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// Background workers: up to `cap` active sessions run at once, counting busy seats and the running non-seat sessions the caller counts, while an idle seat takes none so it keeps its conversation.
    Background {
        /// The active sessions that may run at once.
        cap: usize,
    },
    /// Sessions the person's own session runs: every seat takes room, idle or not, and so does each session running that holds no seat, such as the reader; an idle seat is freed to make room.
    Here {
        /// The sessions that may run at once.
        cap: usize,
    },
}

/// A task that needs a seat, as the change gives it in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Needing {
    /// The task.
    pub task: TaskId,
    /// Its tile.
    pub tile: TileKey,
    /// The model it runs on.
    pub model: Model,
    /// It takes no session that worked another tile, as an audit does.
    pub fresh: bool,
    /// It held a seat before, as a retried or escalated task did, so it goes back to its tile's idle seat whatever its model.
    pub again: bool,
}

/// One move the schedule asks the host to make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assignment {
    /// Give `task` to `seat`, an idle seat; the host wakes its session, or retires it and launches one when it cannot take the task, such as on another model.
    Give {
        /// The task.
        task: TaskId,
        /// The seat.
        seat: SeatId,
    },
    /// Open `seat` for `task`; the host launches a session for it.
    Open {
        /// The task.
        task: TaskId,
        /// The seat.
        seat: SeatId,
    },
    /// Free `seat`, idle, to make room; the host retires its session.
    Free {
        /// The seat.
        seat: SeatId,
    },
}

/// Whether room is available for one more non-seat session, and any idle seats freed to make it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomMade {
    /// Room is open without retiring any seat.
    Open,
    /// Room was made by retiring these idle seats.
    Freed(Vec<SeatId>),
    /// Room is full until an active session ends.
    Full,
}

/// The seats of a job, each a versioned part of its own, so a copy of the table shares every seat and a save writes the seats that moved, and the id the next seat takes, the table's own part. Every move takes the clock of the state that holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seats {
    seats: Arc<BTreeMap<SeatId, Versioned<Seat>>>,
    next: Versioned<SeatId>,
}

impl Seats {
    /// The table of `seats`, the next seat to take at least `next` and strictly above every existing seat id, as the carrying state saved them, each at the first version.
    #[must_use]
    pub fn of(seats: impl IntoIterator<Item = (SeatId, Seat)>, next: SeatId) -> Seats {
        let map: BTreeMap<SeatId, Versioned<Seat>> = (seats.into_iter())
            .map(|(id, seat)| (id, Versioned::restored(seat)))
            .collect();
        let floor = map
            .keys()
            .next_back()
            .map_or(SeatId(0), |max| SeatId(max.0.saturating_add(1)));
        Seats {
            seats: Arc::new(map),
            next: Versioned::restored(next.max(floor)),
        }
    }

    /// The id the next seat takes.
    #[must_use]
    pub fn next(&self) -> SeatId {
        *self.next
    }

    /// The version of the last move of the id the next seat takes.
    #[must_use]
    pub fn table_at(&self) -> PartVersion {
        self.next.at()
    }

    /// The version of seat `id`'s last move.
    #[must_use]
    pub fn at(&self, id: SeatId) -> Option<PartVersion> {
        self.seats.get(&id).map(Versioned::at)
    }

    /// Each seat with the version of its last move.
    pub fn parts(&self) -> impl Iterator<Item = (SeatId, PartVersion, &Seat)> {
        (self.seats.iter()).map(|(id, seat)| (*id, seat.at(), &**seat))
    }

    /// The seat `id`.
    #[must_use]
    pub fn get(&self, id: SeatId) -> Option<&Seat> {
        self.seats.get(&id).map(|seat| &**seat)
    }

    /// Each seat, in id order.
    pub fn iter(&self) -> impl Iterator<Item = (SeatId, &Seat)> {
        self.seats.iter().map(|(id, seat)| (*id, &**seat))
    }

    /// Seat `id`, to move, the move counted by `clock`.
    fn edit(&mut self, id: SeatId, clock: &mut Clock) -> Option<&mut Seat> {
        Arc::make_mut(&mut self.seats)
            .get_mut(&id)
            .map(|seat| seat.edit(clock))
    }

    /// Removes seat `id`.
    fn remove(&mut self, id: SeatId) -> Option<Seat> {
        let seat = Arc::make_mut(&mut self.seats).remove(&id)?;
        Some(Seat::clone(&seat))
    }

    /// The seat that holds or opens for `task`.
    #[must_use]
    pub fn of_task(&self, task: TaskId) -> Option<SeatId> {
        (self.seats.iter())
            .find(|(_, seat)| seat.state.task() == Some(task))
            .map(|(id, _)| *id)
    }

    /// How many seats hold or open a task.
    fn busy(&self) -> usize {
        (self.seats.values())
            .filter(|seat| seat.state.task().is_some())
            .count()
    }

    /// The idle seat whose session takes `need` on its model: one of its tile, else, unless it is fresh, one of another tile of its stage, so a session goes on to its stage's next task rather than a new one starting. A seat never goes to another stage's tile, so a stage's sessions see no other stage's work.
    fn idle_for(&self, need: &Needing) -> Option<SeatId> {
        let idle = || (self.seats.iter()).filter(|(_, seat)| seat.state == SeatState::Idle);
        let runs = |seat: &Seat| seat.model.as_ref() == Some(&need.model);
        let goes_on = |seat: &Seat| !need.fresh && seat.tile.shares_stage(&need.tile);
        (idle().find(|(_, seat)| seat.tile == need.tile && runs(seat)))
            .or_else(|| idle().find(|(_, seat)| goes_on(seat) && runs(seat)))
            .map(|(id, _)| *id)
    }

    /// The idle seat of `tile`, whose session the host starts again where it runs another model.
    fn idle_of(&self, tile: &TileKey) -> Option<SeatId> {
        (self.seats.iter())
            .find(|(_, seat)| seat.tile == *tile && seat.state == SeatState::Idle)
            .map(|(id, _)| *id)
    }

    /// Idle seats whose tile none of `needing` names, in id order.
    fn spares(&self, needing: &[Needing]) -> Vec<SeatId> {
        (self.seats.iter())
            .filter(|(_, seat)| {
                seat.state == SeatState::Idle && !needing.iter().any(|need| need.tile == seat.tile)
            })
            .map(|(id, _)| *id)
            .collect()
    }

    /// The fewest idle seats (excluding tiles in `protect`) to evict so that `self.seats.len() + outside < cap`; none where `outside >= cap` or too few idle spares exist.
    fn in_the_way(&self, cap: usize, outside: usize, protect: &[Needing]) -> Option<Vec<SeatId>> {
        let max_seats = cap.checked_sub(outside)?.checked_sub(1)?;
        let needed = self.seats.len().saturating_sub(max_seats);
        if needed == 0 {
            return Some(Vec::new());
        }
        let mut spares = self.spares(protect);
        if spares.len() < needed {
            return None;
        }
        spares.truncate(needed);
        Some(spares)
    }

    /// Evicts the seats [`Seats::in_the_way`] names, or nothing where the room stays full.
    fn make_room_here(&mut self, cap: usize, outside: usize, protect: &[Needing]) -> RoomMade {
        let Some(freed) = self.in_the_way(cap, outside, protect) else {
            return RoomMade::Full;
        };
        if freed.is_empty() {
            return RoomMade::Open;
        }
        for &seat in &freed {
            self.remove(seat);
        }
        RoomMade::Freed(freed)
    }

    /// Whether [`Seats::room_for_one`] would make room, moving nothing.
    #[must_use]
    pub fn fits_one(&self, room: Room, outside: usize) -> bool {
        match room {
            Room::Background { cap } => self.busy() == 0 && outside < cap,
            Room::Here { cap } => self.in_the_way(cap, outside, &[]).is_some(),
        }
    }

    /// A new seat of `need`'s tile, holding its task, its id and the next counted by `clock`.
    fn open(&mut self, need: &Needing, clock: &mut Clock) -> SeatId {
        let id = *self.next;
        *self.next.edit(clock) = SeatId(id.0 + 1);
        let seat = Seat {
            tile: need.tile.clone(),
            model: Some(need.model.clone()),
            state: SeatState::Holding(need.task),
        };
        Arc::make_mut(&mut self.seats).insert(id, Versioned::new(seat, clock));
        id
    }

    /// The idle seat that takes `need`: for a task that held a seat before, its tile's, whose session the host starts again where it runs another model, so that session's end counts on the task; for a first seating, the one [`Seats::idle_for`] finds.
    fn idle_taking(&self, need: &Needing) -> Option<SeatId> {
        if need.again {
            self.idle_of(&need.tile)
        } else {
            self.idle_for(need)
        }
    }

    /// The moves that seat `needing` in order, each on the idle seat [`Seats::idle_taking`] finds, else on a new one, which takes no room of background workers while it is idle, and in the person's own session on its tile's idle seat before a new one, within `room` beside the `outside` sessions running that hold no seat, each counted by `clock`; a task with no room waits for the next schedule, and in the person's own session holds up no later task whose tile's idle seat waits.
    pub fn schedule(
        &mut self,
        needing: &[Needing],
        room: Room,
        outside: usize,
        clock: &mut Clock,
    ) -> Vec<Assignment> {
        let mut moves = Vec::new();
        for (at, need) in needing.iter().enumerate() {
            if self.of_task(need.task).is_some() {
                continue;
            }
            match room {
                Room::Background { cap } => {
                    if self.busy() + outside >= cap {
                        break;
                    }
                    if let Some(seat) = self.idle_taking(need) {
                        self.give(seat, need, clock);
                        moves.push(Assignment::Give {
                            task: need.task,
                            seat,
                        });
                    } else {
                        let seat = self.open(need, clock);
                        moves.push(Assignment::Open {
                            task: need.task,
                            seat,
                        });
                    }
                }
                Room::Here { cap } => {
                    if self.busy() + outside >= cap {
                        break;
                    }
                    if let Some(seat) =
                        (self.idle_taking(need)).or_else(|| self.idle_of(&need.tile))
                    {
                        self.give(seat, need, clock);
                        moves.push(Assignment::Give {
                            task: need.task,
                            seat,
                        });
                        continue;
                    }
                    match self.make_room_here(cap, outside, &needing[at..]) {
                        RoomMade::Open => {}
                        RoomMade::Freed(freed) => {
                            moves.extend(freed.into_iter().map(|seat| Assignment::Free { seat }));
                        }
                        // The seats that fill the room are idle on tiles later tasks need, which take them.
                        RoomMade::Full => continue,
                    }
                    let seat = self.open(need, clock);
                    moves.push(Assignment::Open {
                        task: need.task,
                        seat,
                    });
                }
            }
        }
        moves
    }

    /// Gives the task of `need` to the idle `seat`, which works its tile on its model from now on.
    fn give(&mut self, seat: SeatId, need: &Needing, clock: &mut Clock) {
        if let Some(seat) = self.edit(seat, clock) {
            seat.tile = need.tile.clone();
            seat.model = Some(need.model.clone());
            seat.state = SeatState::Holding(need.task);
        }
    }

    /// Room for one more session that holds no seat and runs while no task does, such as the reader, beside the `outside` such sessions running.
    pub fn room_for_one(&mut self, room: Room, outside: usize) -> RoomMade {
        match room {
            Room::Background { .. } => {
                if self.fits_one(room, outside) {
                    RoomMade::Open
                } else {
                    RoomMade::Full
                }
            }
            Room::Here { cap } => self.make_room_here(cap, outside, &[]),
        }
    }

    /// Room for one more session that holds no seat and may run beside busy seats, such as a reviewer, beside the `outside` such sessions running.
    pub fn room_beside(&mut self, room: Room, outside: usize) -> RoomMade {
        match room {
            Room::Background { cap } => {
                if self.busy() + outside < cap {
                    RoomMade::Open
                } else {
                    RoomMade::Full
                }
            }
            Room::Here { cap } => self.make_room_here(cap, outside, &[]),
        }
    }

    /// Moves each seat whose tile a tile of `tiles` inherits to that tile, so it keeps its worker, each move counted by `clock`.
    pub fn inherit(&mut self, tiles: &[PlanTile], clock: &mut Clock) {
        let heirs: Vec<(SeatId, &PlanTile)> = (self.seats.iter())
            .filter_map(|(id, seat)| {
                let heir = tiles
                    .iter()
                    .find(|tile| tile.inherits() == Some(&seat.tile))?;
                Some((*id, heir))
            })
            .collect();
        for (id, heir) in heirs {
            if let Some(seat) = self.edit(id, clock) {
                seat.tile = heir.key().clone();
            }
        }
    }

    /// Frees the seat currently holding `task`, if any, returning that seat's id.
    pub fn free_task(&mut self, task: TaskId, clock: &mut Clock) -> Option<SeatId> {
        let seat = self.of_task(task)?;
        if let Some(entry) = self.edit(seat, clock) {
            entry.state = SeatState::Idle;
        }
        Some(seat)
    }

    /// Frees every busy seat, returning the ids of the seats that were holding a task.
    pub fn free_all(&mut self, clock: &mut Clock) -> Vec<SeatId> {
        let busy: Vec<SeatId> = (self.seats.iter())
            .filter(|(_, seat)| seat.state.task().is_some())
            .map(|(id, _)| *id)
            .collect();
        for &id in &busy {
            if let Some(seat) = self.edit(id, clock) {
                seat.state = SeatState::Idle;
            }
        }
        busy
    }

    /// Removes every seat from the table, returning their ids in order.
    pub fn close_all(&mut self) -> Vec<SeatId> {
        let map = Arc::make_mut(&mut self.seats);
        let ids: Vec<SeatId> = map.keys().copied().collect();
        map.clear();
        ids
    }

    /// The seat's session is gone or retired: the seat goes, and the task it held is given back.
    pub fn closed(&mut self, seat: SeatId) -> Option<TaskId> {
        self.remove(seat)?.state.task()
    }

    /// The idle seats whose tile neither `tiles` nor `settled` holds, which no later plan gives a task of their tile, to retire within `room`: each of them in the person's own session, and of background workers only those past `cap` seats, oldest first, since an idle background seat takes no room and its session takes another tile's task.
    #[must_use]
    pub fn unplaced(
        &self,
        tiles: &[PlanTile],
        settled: &[SettledTile],
        room: Option<Room>,
    ) -> Vec<SeatId> {
        let unplaced: Vec<SeatId> = (self.seats.iter())
            .filter(|(_, seat)| seat.state == SeatState::Idle)
            .filter(|(_, seat)| {
                !tiles.iter().any(|tile| *tile.key() == seat.tile)
                    && !settled.iter().any(|tile| *tile.key() == seat.tile)
            })
            .map(|(id, _)| *id)
            .collect();
        match room {
            Some(Room::Background { cap }) => {
                let past = self.seats.len().saturating_sub(cap);
                unplaced.into_iter().take(past).collect()
            }
            Some(Room::Here { .. }) | None => unplaced,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(hash: &str) -> TileKey {
        format!("3k9m2x7q-code-{hash}").parse().unwrap()
    }

    #[test]
    fn room_here_evicts_as_many_idle_seats_as_needed_and_never_exceeds_cap() {
        let mut seats = Seats::of(
            [
                (
                    SeatId(0),
                    Seat {
                        tile: tile("00000001"),
                        model: None,
                        state: SeatState::Idle,
                    },
                ),
                (
                    SeatId(1),
                    Seat {
                        tile: tile("00000002"),
                        model: None,
                        state: SeatState::Idle,
                    },
                ),
                (
                    SeatId(2),
                    Seat {
                        tile: tile("00000003"),
                        model: None,
                        state: SeatState::Idle,
                    },
                ),
            ],
            SeatId(0),
        );
        // `next` is clamped above existing seat ids.
        assert_eq!(seats.next(), SeatId(3));

        // cap == 0 is always full and evicts nothing.
        assert_eq!(seats.room_for_one(Room::Here { cap: 0 }, 0), RoomMade::Full);
        assert_eq!(seats.iter().count(), 3);

        // outside == cap is full and evicts nothing.
        assert_eq!(seats.room_beside(Room::Here { cap: 2 }, 2), RoomMade::Full);
        assert_eq!(seats.iter().count(), 3);

        // cap == 2, outside == 0, 3 idle seats -> must evict 2 idle seats so 1 + 0 < 2.
        assert_eq!(
            seats.room_for_one(Room::Here { cap: 2 }, 0),
            RoomMade::Freed(vec![SeatId(0), SeatId(1)])
        );
        assert_eq!(seats.iter().count(), 1);
        assert_eq!(seats.room_for_one(Room::Here { cap: 2 }, 0), RoomMade::Open);
    }

    #[test]
    fn room_here_evicts_nothing_when_busy_seats_prevent_reaching_cap() {
        let task: TaskId = "t0".parse().unwrap();
        let mut seats = Seats::of(
            [
                (
                    SeatId(0),
                    Seat {
                        tile: tile("00000001"),
                        model: None,
                        state: SeatState::Holding(task),
                    },
                ),
                (
                    SeatId(1),
                    Seat {
                        tile: tile("00000002"),
                        model: None,
                        state: SeatState::Idle,
                    },
                ),
            ],
            SeatId(2),
        );
        // cap == 1, outside == 0: 1 busy seat means even freeing SeatId(1) leaves 1 + 0 >= 1.
        assert_eq!(seats.room_beside(Room::Here { cap: 1 }, 0), RoomMade::Full);
        assert_eq!(seats.iter().count(), 2);
        // cap == 2, outside == 0: 1 busy + 1 idle seat evicts the idle seat to make room beside.
        assert_eq!(
            seats.room_beside(Room::Here { cap: 2 }, 0),
            RoomMade::Freed(vec![SeatId(1)])
        );
        assert_eq!(seats.iter().count(), 1);
        assert_eq!(seats.room_beside(Room::Here { cap: 2 }, 0), RoomMade::Open);
    }

    #[test]
    fn a_first_seating_goes_on_a_stage_session_of_its_model_and_a_later_one_back_to_its_tile() {
        let strong = Model::of(None, Some(Tier::STRONG));
        let standard = Model::of(None, Some(Tier::STANDARD));
        let idle = |hash: &str, model: &Model| Seat {
            tile: tile(hash),
            model: Some(model.clone()),
            state: SeatState::Idle,
        };
        let mut seats = Seats::of(
            [
                (SeatId(0), idle("00000001", &standard)),
                (SeatId(1), idle("00000002", &strong)),
            ],
            SeatId(2),
        );
        let need = |task: &str, hash: &str, model: &Model, fresh: bool, again: bool| Needing {
            task: task.parse().unwrap(),
            tile: tile(hash),
            model: model.clone(),
            fresh,
            again,
        };
        let room = Room::Background { cap: 4 };
        let mut clock = Clock::default();
        let give = |task: &str, seat| Assignment::Give {
            task: task.parse().unwrap(),
            seat: SeatId(seat),
        };
        let open = |task: &str, seat| Assignment::Open {
            task: task.parse().unwrap(),
            seat: SeatId(seat),
        };

        // A strong task of the first tile takes the second tile's strong session, not its own
        // tile's standard one.
        let first = [need("t0", "00000001", &strong, false, false)];
        assert_eq!(seats.schedule(&first, room, 0, &mut clock), [give("t0", 1)]);
        // An audit opens a session of its own beside the idle standard one of its stage.
        let audit = [need("t1", "00000003", &standard, true, false)];
        assert_eq!(seats.schedule(&audit, room, 0, &mut clock), [open("t1", 2)]);
        // A task that held a seat goes back to its tile's idle seat on another model.
        let again = [need("t2", "00000001", &strong, false, true)];
        assert_eq!(seats.schedule(&again, room, 0, &mut clock), [give("t2", 0)]);
    }

    /// Every idle seat stands on a tile a later task needs, and the first task may take none of them.
    #[test]
    fn an_idle_seat_a_later_task_needs_stalls_no_schedule() {
        let model = Model::of(None, Some(Tier::STRONG));
        let mut seats = Seats::of(
            [(
                SeatId(0),
                Seat {
                    tile: tile("00000001"),
                    model: Some(model.clone()),
                    state: SeatState::Idle,
                },
            )],
            SeatId(1),
        );
        let need = |task: &str, key: &str| Needing {
            task: task.parse().unwrap(),
            tile: key.parse().unwrap(),
            model: model.clone(),
            fresh: false,
            again: false,
        };
        let needing = [
            need("t0", "3k9m2x7q-docs-00000009"),
            need("t1", "3k9m2x7q-code-00000001"),
        ];
        let moves = seats.schedule(&needing, Room::Here { cap: 1 }, 0, &mut Clock::default());
        assert!(
            !moves.is_empty(),
            "nothing runs and a seat waits for t1, yet no task is seated"
        );
    }
}
