const SOURCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/ios/LiveActivityWidget/VoxisActivityView.swift"
));

fn lock_screen_view() -> &'static str {
    SOURCE
        .split("private struct VoxisActivityLockScreenView")
        .nth(1)
        .expect("the source gate needs the Lock Screen Voxis Live Activity view")
}

#[test]
fn lock_screen_stop_never_wraps_when_the_timer_is_wide() {
    let source = lock_screen_view();
    assert!(
        source.contains("Spacer(minLength: 0)"),
        "the timer and Stop control must compete for real card width, not lose 12 points to an empty spacer"
    );
    assert!(
        !source.contains("Spacer(minLength: 12)"),
        "the old fixed spacer makes Stop wrap when a long timer consumes the Lock Screen row"
    );

    let stop = source
        .split("Button(intent: StopDictationIntent())")
        .nth(1)
        .expect("the Lock Screen Live Activity must retain its Stop control");
    let label = stop
        .split("Label(\"Stop\", systemImage: \"stop.fill\")")
        .nth(1)
        .expect("the Stop intent must retain its visible Stop label");
    let line_limit = label.find(".lineLimit(1)").expect("Stop must keep one unwrapped line");
    let fixed = label.find(".fixedSize(horizontal: true, vertical: false)").expect("Stop must retain its intrinsic horizontal width");
    assert!(
        line_limit < fixed,
        "the one-line rule must apply before the intrinsic-width rule to the Stop label"
    );
}
