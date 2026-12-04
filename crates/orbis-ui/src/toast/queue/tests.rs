use super::*;

#[test]
fn queue_lifecycle_pause_cap_and_in_place_resolve() {
    let t0 = Instant::now();
    let mut q = ToastQueue::new();
    let id = q.push_at(ToastKind::Loading, "Scanning...", t0);
    assert!(q.step(t0 + Duration::from_secs(10)));
    assert_eq!(q.items.len(), 1);

    q.resolve_at(id, ToastKind::Success, "Imported 12 tracks", t0 + Duration::from_secs(10));
    assert_eq!(q.items[0].kind, ToastKind::Success);

    q.expanded = true;
    assert!(!q.tick(t0 + Duration::from_secs(15)));
    assert!(q.items[0].dismissed_at.is_none());

    q.expanded = false;
    assert!(q.tick(t0 + Duration::from_secs(18)));
    assert!(q.items[0].dismissed_at.is_some());
    assert!(q.tick(t0 + Duration::from_secs(19)));
    assert!(q.is_empty());

    for i in 0..6 {
        q.push_at(ToastKind::Blank, format!("msg {i}"), t0 + Duration::from_secs(20));
    }
    // No cap: every toast stays alive (the renderer stacks them past STACK_AFTER).
    assert_eq!(q.live_count(), 6);
    q.expanded = true;
    assert!(!q.tick(t0 + Duration::from_secs(29)));
    assert_eq!(q.live_count(), 6);
    q.expanded = false;

    // Persistent update toast stays alive indefinitely even after transient toasts expire & exit.
    let upd_id = q.push_at(ToastKind::Update, "Update v0.2.0 available", t0 + Duration::from_secs(30));
    assert!(q.tick(t0 + Duration::from_secs(40))); // expires Blank toasts
    assert!(q.tick(t0 + Duration::from_secs(41))); // clears exit-finished Blank toasts
    assert!(!q.tick(t0 + Duration::from_secs(3600))); // update toast never auto-dismisses
    assert_eq!(q.items.len(), 1);
    assert!(q.items.iter().any(|t| t.id == upd_id && t.closable && t.dismissed_at.is_none()));
    q.dismiss_at(upd_id, t0 + Duration::from_secs(3601));
    assert!(q.items.iter().any(|t| t.id == upd_id && t.dismissed_at.is_some()));
}

#[test]
fn inbox_logs_settled_toasts_folds_repeats_and_keeps_one_update() {
    let t0 = Instant::now();
    let mut q = ToastQueue::new();
    let id = q.push_at(ToastKind::Loading, "Scanning...", t0);
    assert!(q.inbox.is_empty(), "loading is not news yet");
    q.resolve_at(id, ToastKind::Success, "Imported 12 tracks", t0);
    q.resolve_at(id, ToastKind::Error, "Scan failed", t0);
    assert_eq!(q.inbox.len(), 1, "one toast id keeps one entry");
    assert_eq!(q.inbox[0].kind, ToastKind::Error);

    q.push_at(ToastKind::Error, "Device lost", t0);
    q.push_at(ToastKind::Error, "Device lost", t0);
    assert_eq!(q.inbox.len(), 2);
    assert_eq!(q.inbox[0].count, 2);

    q.push_update("v1");
    q.push_update("v2");
    assert_eq!(q.inbox.iter().filter(|e| e.kind == ToastKind::Update).count(), 1);
    assert_eq!(q.unread_count(), 3);
    assert!(q.ring_secs(Instant::now()).is_some());
    q.mark_all_read();
    assert_eq!(q.unread_count(), 0);
    assert!(q.ring_secs(Instant::now()).is_none());

    q.push_at(ToastKind::Blank, "Shuffle off", t0);
    assert_eq!(q.inbox.len(), 3, "acknowledgements stay out of the inbox");

    for i in 0..100 {
        q.push_at(ToastKind::Success, format!("m{i}"), t0);
    }
    assert_eq!(q.inbox.len(), INBOX_CAP);
}

#[test]
fn persistent_toast_does_not_animate_until_dismissed() {
    let t0 = Instant::now();
    let mut q = ToastQueue::new();
    let upd_id = q.push_at(ToastKind::Update, "Update available", t0);
    assert!(!q.animating());
    q.dismiss_at(upd_id, t0);
    assert!(q.animating());
    let mut q2 = ToastQueue::new();
    q2.push_at(ToastKind::Success, "Saved", t0);
    assert!(q2.animating());
}
