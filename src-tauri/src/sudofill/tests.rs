use super::*;

const CLASSIC: &[u8] = b"[sudo] password for ali: ";
const SUDO_RS: &[u8] = b"[sudo: authenticate] Password: ";

fn watch() -> Watch {
    Watch::eager("ali".into(), Arc::new(|_| {}))
}

fn watched() -> (Watch, Arc<Mutex<Vec<Option<Offer>>>>) {
    let changes = Arc::new(Mutex::new(Vec::new()));
    let sink = changes.clone();
    (Watch::eager("ali".into(), Arc::new(move |offer| sink.lock().unwrap().push(offer))), changes)
}

fn at_every_split(bytes: &[u8], check: impl Fn(&Watch)) {
    for split in 0..=bytes.len() {
        let w = watch();
        w.output(&bytes[..split]);
        w.output(&bytes[split..]);
        check(&w);
    }
}

macro_rules! recording {
    ($version:literal, $scenario:literal) => {
        include_bytes!(concat!("fixtures/", $version, "-", $scenario, ".bin"))
    };
}

macro_rules! recordings {
    ($version:literal, $user:expr, $typing_visible:literal) => {{
        let prompts: &[&[u8]] = &[
            recording!($version, "first-prompt"),
            recording!($version, "validate"),
            recording!($version, "other-user"),
            recording!($version, "from-bash"),
            recording!($version, "german"),
            recording!($version, "japanese"),
            recording!($version, "wrong-password"),
        ];
        for bytes in prompts {
            at_every_split(bytes, |w| {
                let offer = w.current().expect(concat!($version, " should finish with a prompt"));
                assert_eq!(offer.user.as_deref(), $user);
                assert!(!offer.repeat);
            });
        }
        let no_prompt: &[&[u8]] = &[
            recording!($version, "correct-password"),
            recording!($version, "non-interactive"),
            recording!($version, "nopasswd"),
            recording!($version, "pwfeedback"),
        ];
        for bytes in no_prompt {
            at_every_split(bytes, |w| assert_eq!(w.current(), None));
        }

        at_every_split(recording!($version, "typing"), |w| {
            assert_eq!(w.current().is_some(), !$typing_visible);
            w.input(b"abc");
            assert_eq!(w.current(), None);
        });

        let first = recording!($version, "first-prompt");
        let retry = recording!($version, "wrong-password").strip_prefix(first.as_slice()).unwrap();
        for split in 0..=retry.len() {
            let w = watch();
            w.output(first);
            assert!(w.take(w.current().unwrap().id));
            w.output(&retry[..split]);
            w.output(&retry[split..]);
            assert!(w.current().unwrap().repeat);
        }
    }};
}

#[test]
fn classic_debian_recordings() {
    recordings!("classic-debian", Some("ali"), false);
}

#[test]
fn classic_ubuntu_recordings() {
    recordings!("classic-ubuntu24.04", Some("ali"), false);
}

#[test]
fn sudo_rs_ubuntu_25_recordings() {
    recordings!("rs-ubuntu25.10", None, false);
}

#[test]
fn sudo_rs_ubuntu_26_recordings() {
    recordings!("rs-ubuntu26.04", None, true);
}

#[test]
fn localized_prompts() {
    for line in [
        "[sudo] password for ali:",
        "[sudo] Passwort für ali:",
        "[sudo] contraseña para ali:",
        "[sudo] senha para ali:",
        "[sudo] пароль для ali:",
        "[sudo] ali 的密码：",
        "[sudo] ali 的密碼：",
        "[sudo] ali のパスワード:",
        "[sudo] گذرواژهٔ ali:",
    ] {
        for suffix in ["", " "] {
            let prompt = format!("{line}{suffix}");
            at_every_split(prompt.as_bytes(), |w| assert_eq!(w.current().unwrap().user.as_deref(), Some("ali")));
            let other = prompt.replace("ali", "bob");
            at_every_split(other.as_bytes(), |w| assert_eq!(w.current(), None));
        }
    }
    for line in [
        "[sudo: authenticate] Mot de passe : ",
        "[sudo: authenticate] Passwort: ",
        "[sudo: authenticate] パスワード:",
        "[sudo: authenticate] 密码：",
        "[sudo: authenticate] Пароль: ",
    ] {
        at_every_split(line.as_bytes(), |w| assert_eq!(w.current().unwrap().user, None));
    }
}

#[test]
fn shell_integration_and_colours_are_harmless() {
    let bytes = b"\x1b]133;C\x07\x1b]7;file:///repo\x1b\\\x1b]0;title\x07\x1b[?2004h$ sudo id\r\n\x1b[?2004l\r\x1b[1;38:2::255:0:0m[sudo]\x1b[m password for ali: ";
    at_every_split(bytes, |w| assert_eq!(w.current().unwrap().user.as_deref(), Some("ali")));
}

#[test]
fn prompts_after_zsh_and_fish_are_offered() {
    let recordings: [&[u8]; 4] = [
        recording!("classic-debian", "from-zsh"),
        recording!("classic-debian", "from-fish"),
        recording!("rs-ubuntu26.04", "from-zsh"),
        recording!("rs-ubuntu26.04", "from-fish"),
    ];
    for bytes in recordings {
        at_every_split(bytes, |watch| assert!(watch.current().is_some()));
    }
}

#[test]
fn only_key_modes_and_plain_ascii_are_harmless_before_a_prompt() {
    let offered = |before: &str| {
        let watch = watch();
        watch.output(format!("{before}[sudo] password for ali: ").as_bytes());
        watch.current().is_some()
    };
    for ok in ["\x1b(B", "\x1b=", "\x1b>", "\x1b[>4;0m", "\x1b[>4m", "\x1b[=0u", "\x1b[<u", "\x1b[>1u"] {
        assert!(offered(ok), "{ok:?}");
    }
    // Line drawing, another character set, restoring a saved cursor (`ESC [ u`), and lookalikes.
    for bad in ["\x1b(0", "\x1b(A", "\x1b)B", "\x1b[u", "\x1b[>4;0H", "\x1b[=0J", "\x1b(\x1b[2J", "\x1b7", "\x1b8"] {
        assert!(!offered(bad), "{bad:?}");
    }
}

#[test]
fn untrusted_and_incomplete_output_is_refused() {
    let cases: &[&[u8]] = &[
        b" [sudo] password for ali: ",
        b"[sudo] password for ali",
        b"[sudo] password for ali:  ",
        b"[sudo] password for ali: \r\n",
        b"[sudo] password for ali: *",
        b"\t[sudo] password for ali: ",
        b"[sudo] password for a\xffli: ",
        b"[sudo] password for ali: \xc3",
        b"[sudo] password for ali:\r ",
        b"x\r[sudo] password for ali: ",
        b"[sudo] password for ali: \x08",
        b"\x1b[2K[sudo] password for ali: ",
        b"\x1b[1G[sudo] password for ali: ",
        b"\x1b[1;31 [sudo] password for ali: ",
        b"\x1b]0;\n[sudo] password for ali: \x07",
        b"\x1bPq\x07\n[sudo] password for ali: \x1b\\",
        b"%output %3 [sudo] password for ali: ",
        b"[sudo: authenticate] Password: appended text:",
        b"[sudo: authenticate] Password:123",
        b"[sudo: authenticate] : ",
        b"[sudo: authenticate] Password for bob: ",
        b"[sudo: authenticate] Password for root: ",
        b"[sudo: authenticate] Verification code: ",
        b"[sudo: authenticate] New password: ",
        b"[sudo: authenticate] Current password: ",
        b"[sudo: authenticate] Secret:\x1b",
        b"[sudo: authenticate] Pass\xe2\x80\xaeword: ",
    ];
    for bytes in cases {
        at_every_split(bytes, |w| assert_eq!(w.current(), None, "{bytes:?}"));
    }
}

#[test]
fn alternate_screen_is_refused_until_it_exits() {
    for enter in [
        "\x1b[?47h",
        "\x1b[?1047h",
        "\x1b[?2004;01049h",
        "\x1b[?1049:0h",
        "\u{9b}?1049h",
        "\x1b]0;title\x1b[?1049h",
        "\x1b[?10\x0749h",
    ] {
        let hidden = format!("{enter}\r\n[sudo] password for ali: ");
        at_every_split(hidden.as_bytes(), |w| {
            assert_eq!(w.current(), None, "{enter:?}");
            w.output(b"\x1b[?1049l\r\n");
            w.output(CLASSIC);
            assert!(w.current().is_some());
        });
    }
}

#[test]
fn an_ignored_mode_parameter_cannot_reenable_offers_in_the_alternate_screen() {
    let w = watch();
    w.output(b"\x1b[?1049h\r\n");
    w.output(format!("\x1b[?{}1049l\r\n", ";".repeat(32)).as_bytes());
    w.output(CLASSIC);
    assert_eq!(w.current(), None);
}

#[test]
fn oversized_lines_and_strings_cannot_expose_an_embedded_prompt() {
    let w = watch();
    w.output(b"[sudo: authenticate] ");
    w.output(&[b'x'; 4096]);
    w.output(b": ");
    assert_eq!(w.current(), None);
    w.output(b"\r\n\x1b]2;");
    w.output(&[b'x'; 8192]);
    w.output(b"\r\n");
    w.output(CLASSIC);
    w.output(b"\x1b\\");
    assert_eq!(w.current(), None);
    w.output(b"\r\n");
    w.output(CLASSIC);
    assert!(w.current().is_some());
}

#[test]
fn offer_ids_follow_new_lines_and_forged_ids_do_nothing() {
    let (w, changes) = watched();
    w.output(&CLASSIC[..CLASSIC.len() - 1]);
    let first = w.current().unwrap();
    w.output(b" ");
    w.output(b"");
    w.input(b"");
    assert_eq!(w.current(), Some(first.clone()));
    assert!(!w.take(first.id + 1));
    w.dismiss(first.id + 1);
    assert_eq!(*changes.lock().unwrap(), [Some(first.clone())]);

    w.output(b"\r\n[sudo] password for ali: ");
    let second = w.current().unwrap();
    assert!(second.id > first.id);
    assert!(!w.take(first.id));
    assert!(w.take(second.id));
    assert!(!w.take(second.id));
    w.output(b"\x1b[m");
    assert_eq!(w.current(), None);
    assert_eq!(*changes.lock().unwrap(), [Some(first), Some(second), None]);
}

#[test]
fn typing_and_unrelated_output_withdraw_the_offer() {
    let w = watch();
    w.output(CLASSIC);
    w.output(b"\r");
    assert_eq!(w.current(), None);
    w.output(b"\n");
    w.output(SUDO_RS);
    let id = w.current().unwrap().id;
    w.input(b"x");
    assert!(!w.take(id));
    w.output(b"\x1b[0m");
    assert_eq!(w.current(), None);
    w.output(b"\r\n");
    w.output(SUDO_RS);
    let offer = w.current().unwrap();
    assert!(offer.id > id);
    assert!(!offer.repeat);
    w.dismiss(offer.id);
    w.output(b"\x1b[m");
    assert_eq!(w.current(), None);
}

#[test]
fn typing_between_a_fill_and_a_new_prompt_resets_repeat() {
    let w = watch();
    w.output(SUDO_RS);
    assert!(w.take(w.current().unwrap().id));
    w.input(b"\x1b[I");
    w.output(b"\r\n");
    w.output(SUDO_RS);
    assert!(w.current().unwrap().repeat);
    w.input(b"wrong\r");
    w.output(b"\r\n");
    w.output(SUDO_RS);
    assert!(!w.current().unwrap().repeat);
}

#[test]
fn typing_on_a_blank_line_allows_a_fresh_prompt() {
    let w = watch();
    w.input(b"sudo -v\r");
    w.output(CLASSIC);
    assert!(w.current().is_some());
}

#[test]
fn each_terminal_report_leaves_an_offer_alone_at_every_split() {
    let reports: &[&[u8]] = &[
        b"\x1b[I",
        b"\x1b[O",
        b"\x1b[M \xe9\xc9",
        b"\x1b[<0;10;12M",
        b"\x1b[<0;10;12m",
        b"\x1b[32;10;12M",
        b"\x1b[160;10;12M",
        b"\x1b[12;10R",
        b"\x1b[?12;10R",
        b"\x1b[?1;2c",
        b"\x1b[>0;276;0c",
        b"\x1b[?2004;1$y",
        b"\x1b[4;2$y",
        b"\x1b]4;1;rgb:ffff/0000/aaaa\x07",
        b"\x1b]10;rgb:ffff/0000/aaaa\x1b\\",
        b"\x1b]11;rgb:ffff/0000/aaaa\x1b\\",
        b"\x1b]12;rgb:ffff/0000/aaaa\x1b\\",
        b"\x1b[0n",
        b"\x1b[4;480;640t",
        b"\x1bP1$r2 q\x1b\\",
    ];
    for bytes in reports {
        for split in (0..=bytes.len()).filter(|n| *n != 1) {
            let (w, changes) = watched();
            w.output(CLASSIC);
            let offer = w.current().unwrap();
            w.input(&bytes[..split]);
            w.input(&bytes[split..]);
            assert_eq!(w.current(), Some(offer.clone()), "{bytes:?} at {split}");
            assert_eq!(*changes.lock().unwrap(), [Some(offer.clone())]);
            assert!(w.take(offer.id));
        }
    }
}

#[test]
fn unknown_escape_sequences_and_mixed_typing_cancel_the_offer() {
    let input: &[&[u8]] = &[
        b"\x1b[1;2A",
        b"\x1b[200~clipboard\x1b[201~",
        b"\x1b[O\x1b[I\x03",
        b"\x1b]0;rgb:1/2/3\x07",
        b"\x1b]10;rgb:1/2/3/4\x07",
        b"\x1b[<1;2R",
        b"\x1b[?1;2;3$y",
        b"\x1b[M\x1b[O",
    ];
    for bytes in input {
        for split in 0..=bytes.len() {
            let w = watch();
            w.output(CLASSIC);
            w.input(&bytes[..split]);
            w.input(&bytes[split..]);
            assert_eq!(w.current(), None, "{bytes:?} at {split}");
        }
    }
}

#[test]
fn a_partial_report_cannot_authorize_a_fill() {
    let w = watch();
    w.output(CLASSIC);
    let offer = w.current().unwrap();
    w.input(b"\x1b[");
    assert!(!w.take(offer.id));
    w.input(b"O");
    assert!(w.take(offer.id));
}

#[tokio::test(start_paused = true)]
async fn expires_and_notifies_even_when_the_session_is_idle() {
    let (w, changes) = watched();
    w.output(CLASSIC);
    let offer = w.current().unwrap();
    tokio::time::advance(OFFER_TTL - Duration::from_secs(1)).await;
    w.input(b"\x1b[O");
    w.output(b"\x1b[m");
    assert_eq!(w.current(), Some(offer.clone()));
    tokio::time::advance(Duration::from_secs(1)).await;
    tokio::task::yield_now().await;
    assert_eq!(*changes.lock().unwrap(), [Some(offer.clone()), None]);
    assert!(!w.take(offer.id));
    w.output(b"\x1b[m");
    assert_eq!(w.current(), None);
}

#[test]
fn notify_can_read_the_watch() {
    let shared = Arc::new(Mutex::new(Weak::<Watch>::new()));
    let slot = shared.clone();
    let w = Arc::new(Watch::eager(
        "ali".into(),
        Arc::new(move |offer| {
            let w = slot.lock().unwrap().upgrade().unwrap();
            assert_eq!(w.current(), offer);
        }),
    ));
    *shared.lock().unwrap() = Arc::downgrade(&w);
    w.output(CLASSIC);
    assert!(w.take(w.current().unwrap().id));
}

#[test]
fn a_secret_is_not_shown() {
    assert_eq!(format!("{:?}", Secret::new(b"synthetic password".to_vec())), "[hidden]");
}

#[test]
fn a_prompt_on_a_cleared_screen_or_line_is_offered() {
    for before in [
        "$ clear && sudo id\r\n\x1b[H\x1b[2J\x1b[3J",
        "$ clear && sudo id\r\n\x1b[H\x1b[J",
        "\x1b[H\x1b[2J",
        "working... 80%\r\x1b[K",
        "\x07",
        "\x1b[?25h",
        "\x1b[?12l\x1b[?25h",
    ] {
        let bytes = format!("{before}[sudo] password for ali: ");
        at_every_split(bytes.as_bytes(), |w| assert!(w.current().is_some(), "{before:?}"));
    }
    // Erasing without being at the start leaves something else on the line, or the cursor in the middle of it.
    for before in ["x\x1b[2J", "\x1b[2;1H\x1b[2J", "\x1b[Hx\x1b[2J", "x\x1b[K", "\x1b[?1049h\x1b[H\x1b[2J", "\x1b[H\x1b[2J\x1b[5C"] {
        let bytes = format!("{before}[sudo] password for ali: ");
        at_every_split(bytes.as_bytes(), |w| assert_eq!(w.current(), None, "{before:?}"));
    }
}

#[test]
fn clearing_the_screen_ends_an_offer_and_allows_the_next() {
    let w = watch();
    w.output(CLASSIC);
    let first = w.current().unwrap();
    w.output(b"\x1b[H\x1b[2J");
    assert_eq!(w.current(), None);
    w.output(CLASSIC);
    assert!(w.current().unwrap().id > first.id);
}

#[test]
fn escape_by_itself_is_a_key() {
    let w = watch();
    w.output(CLASSIC);
    w.input(b"\x1b");
    assert_eq!(w.current(), None);
}

#[test]
fn a_prompt_long_after_a_fill_is_not_called_a_repeat() {
    let w = watch();
    w.output(CLASSIC);
    assert!(w.take(w.current().unwrap().id));
    w.output(b"\r\nReading package lists\r\nBuilding\r\nDone\r\n");
    w.output(CLASSIC);
    assert!(!w.current().unwrap().repeat);
}

#[test]
fn the_end_of_a_session_ends_its_offer() {
    let (w, changes) = watched();
    w.output(CLASSIC);
    let offer = w.current().unwrap();
    w.end();
    assert!(!w.take(offer.id));
    // Nor does a new prompt bring one back.
    w.output(b"\r\n");
    w.output(CLASSIC);
    assert_eq!(w.current(), None);
    assert_eq!(*changes.lock().unwrap(), [Some(offer), None]);
}

#[tokio::test(start_paused = true)]
async fn an_offer_cannot_be_taken_until_it_has_stood_a_moment() {
    let w = Watch::new("ali".into(), Arc::new(|_| {}));
    w.output(CLASSIC);
    let first = w.current().unwrap().id;
    assert!(!w.ready(first) && !w.take(first));
    tokio::time::advance(SETTLE - Duration::from_millis(1)).await;
    assert!(!w.take(first));
    // Too early uses nothing up. A new prompt starts the wait over.
    tokio::time::advance(Duration::from_millis(1)).await;
    assert!(w.ready(first) && !w.ready(first + 1));
    w.output(b"\r\n");
    w.output(CLASSIC);
    let second = w.current().unwrap().id;
    assert!(!w.take(second));
    tokio::time::advance(SETTLE).await;
    assert!(w.take(second));
}
