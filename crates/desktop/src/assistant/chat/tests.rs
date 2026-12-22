use super::*;

#[test]
fn chat_persists_turns_and_resumes_by_id() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let mut chat = Chat {
        id: "chat-test".into(),
        session: Session::default(),
        home: Some(home.to_path_buf()),
    };
    chat.push_user("draw a spark");
    chat.push_assistant("done");
    assert_eq!(chat.turns().len(), 2);
    assert_eq!(chat.list(), ["chat-test"]);
    let mut restored = Chat {
        id: new_id(),
        session: Session::default(),
        home: Some(home.to_path_buf()),
    };
    let turns = restored.resume("chat-test").unwrap();
    assert_eq!(turns.len(), 2);
    assert_eq!(restored.id(), "chat-test");
    assert!(restored.resume("../escape").is_err());
}

#[test]
fn reset_starts_a_new_conversation_id() {
    let mut chat = Chat::default();
    let first = chat.id().to_owned();
    chat.push_user("hello");
    chat.reset();
    assert!(chat.turns().is_empty());
    assert_ne!(chat.id(), first);
}
