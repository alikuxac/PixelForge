use super::*;
use crate::protocol::Role;

#[test]
fn sessions_round_trip_and_reject_unsafe_ids() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let mut session = Session::default();
    session.push(Turn::user("draw a spark"));
    session.push(Turn::assistant("done"));
    save(home, "chat-1", &session).unwrap();
    let loaded = load(home, "chat-1").unwrap();
    assert_eq!(loaded.turns.len(), 2);
    assert_eq!(loaded.turns[0].role, Role::User);
    assert_eq!(loaded.turns[1].text, "done");
    assert_eq!(list(home), ["chat-1"]);
    assert!(load(home, "../escape").is_err());
    assert!(load(home, "").is_err());
    delete(home, "chat-1").unwrap();
    assert!(list(home).is_empty());
    delete(home, "chat-1").unwrap();
}

#[test]
fn long_sessions_drop_the_oldest_turns() {
    let mut session = Session::default();
    for i in 0..(MAX_TURNS + 5) {
        session.push(Turn::user(format!("turn {i}")));
    }
    assert_eq!(session.turns.len(), MAX_TURNS);
    assert_eq!(session.turns[0].text, "turn 5");
}
