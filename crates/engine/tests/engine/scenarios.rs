//! What the engine must do, one scenario each. Every scenario opens its own views; the runner
//! closes them afterwards.

use std::time::{Duration, Instant};

use browser_engine::{EngineCommand, InputEvent, Modifiers, PointerButton, ViewId, ViewSize};

use crate::probe::{Probe, pixel};
use crate::processes::{self, WEB_PROCESS};
use crate::tls_server::UntrustedTlsServer;

pub struct Scenario {
    pub name: &'static str,
    pub run: fn(&mut Probe) -> Result<(), String>,
}

/// In running order. The last one drops the engine, so nothing can follow it. Scenarios that
/// need frames or input are Linux only: the macOS engine leaves both to the window that shows
/// its views. So are those that read Linux's /proc.
pub const SCENARIOS: &[Scenario] = &[
    #[cfg(target_os = "linux")]
    Scenario {
        name: "frame_has_the_view_size_and_the_page_pixels",
        run: frame,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "click_changes_the_title",
        run: click,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "typed_keys_change_the_title",
        run: typed_keys,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "editing_keys_and_shortcuts_reach_the_page",
        run: editing_keys,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "scroll_changes_the_title",
        run: scroll,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "buttons_and_modifiers_reach_the_page",
        run: buttons_and_modifiers,
    },
    Scenario {
        name: "back_and_forward_after_a_second_load",
        run: back_and_forward,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "resize_while_loading_gives_frames_of_the_new_size",
        run: resize_while_loading,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "view_without_area_survives",
        run: view_without_area,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "scale_two_doubles_the_frame",
        run: scale,
    },
    Scenario {
        name: "dark_mode_reaches_prefers_color_scheme",
        run: dark_mode,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "two_views_keep_their_own_state_and_share_a_cookie",
        run: two_views,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "hidden_view_draws_no_frames",
        run: hidden_view,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "blank_target_is_requested_and_not_opened",
        run: blank_target,
    },
    Scenario {
        name: "page_icon_arrives_as_pixels",
        run: page_icon,
    },
    Scenario {
        name: "permission_request_is_denied",
        run: permission,
    },
    Scenario {
        name: "untrusted_certificate_fails_the_load",
        run: untrusted_certificate,
    },
    Scenario {
        name: "unresolvable_host_fails_the_load",
        run: unresolvable_host,
    },
    Scenario {
        name: "reload_after_a_failed_load_tries_the_address_again",
        run: reload_after_failure,
    },
    #[cfg(target_os = "macos")]
    Scenario {
        name: "profiles_keep_their_own_cookies",
        run: profiles_keep_their_own_cookies,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "killed_web_process_is_reported_and_reload_recovers",
        run: killed_web_process,
    },
    #[cfg(target_os = "linux")]
    Scenario {
        name: "dropped_engine_leaves_no_process_and_keeps_its_cookies",
        run: dropped_engine,
    },
];

const VIEW_SIZE: ViewSize = ViewSize {
    width: 800,
    height: 600,
};
const SMALLER_SIZE: ViewSize = ViewSize {
    width: 640,
    height: 480,
};
const HIDPI_SCALE: f64 = 2.0;

// Where page.html puts its parts, in logical pixels.
const RED_BLOCK: (u32, u32) = (90, 90);
const PAGE_CORNER: (u32, u32) = (5, 5);
const BUTTON: (f64, f64) = (280., 60.);
const INPUT: (f64, f64) = (350., 115.);
const BLANK_TARGET_LINK: (f64, f64) = (280., 165.);

const RED: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [255, 0, 0, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

const ICON_SIZE: u32 = 16;
/// Long enough for a navigation or a run of frames to show up if one were coming.
const QUIET_TIME: Duration = Duration::from_millis(700);
const EXIT_TIMEOUT: Duration = Duration::from_secs(10);
const BACKSPACE_KEYSYM: u32 = 0xff08;
const CONTROL: Modifiers = Modifiers {
    shift: false,
    control: true,
    alt: false,
    meta: false,
};

fn ensure(is_met: bool, failure: impl FnOnce() -> String) -> Result<(), String> {
    if is_met { Ok(()) } else { Err(failure()) }
}

/// Whether the engine hands out frames; on macOS the window draws the views itself.
const ENGINE_DRAWS_FRAMES: bool = cfg!(target_os = "linux");

/// Opens page.html and waits until it has loaded and, where the engine draws, drawn.
fn open_page(probe: &mut Probe) -> Result<ViewId, String> {
    let view = probe.open(VIEW_SIZE, 1.0, probe.server.url("page.html"));
    probe.wait_until("page.html loaded and drawn", |probe| {
        let state = probe.view(view);
        state.title == "loaded"
            && !state.is_loading
            && (!ENGINE_DRAWS_FRAMES || state.pixel(RED_BLOCK.0, RED_BLOCK.1) == Some(RED))
    })?;
    Ok(view)
}

fn frame(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;
    let state = probe.view(view);
    let frame = state.frame.as_ref().expect("open_page waited for a frame");

    ensure(
        state.frame_size() == Some((VIEW_SIZE.width, VIEW_SIZE.height)),
        || format!("frame is {:?}, view is {VIEW_SIZE:?}", state.frame_size()),
    )?;
    ensure(
        frame.pixels.len() == (VIEW_SIZE.width * VIEW_SIZE.height * 4) as usize,
        || format!("frame has {} bytes", frame.pixels.len()),
    )?;
    let corner = state.pixel(PAGE_CORNER.0, PAGE_CORNER.1);
    ensure(corner == Some(WHITE), || {
        format!("page background is {corner:?}, expected {WHITE:?}")
    })
}

fn click(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;
    let title_before = probe.view(view).title.clone();

    probe.click(view, BUTTON.0, BUTTON.1);

    probe.wait_for_title(view, "clicked")?;
    ensure(title_before == "loaded", || {
        format!("title before the click was {title_before:?}")
    })
}

fn typed_keys(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;
    probe.send(EngineCommand::SetFocused {
        view,
        focused: true,
    });
    probe.click(view, INPUT.0, INPUT.1);
    // A key sent right behind the click reached the page before the click had moved the focus,
    // and the first letter was lost. Nobody types that fast; a test does.
    probe.wait_for_title(view, "focused")?;
    let title_before = probe.view(view).title.clone();

    // Lower case, a shifted letter, punctuation, a Latin-1 letter and one outside Latin-1.
    probe.type_text(view, "Hello, wörld €");

    probe.wait_for_title(view, "typed:Hello, wörld €")?;
    ensure(title_before == "focused", || {
        format!("title before typing was {title_before:?}")
    })
}

fn editing_keys(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;
    probe.send(EngineCommand::SetFocused {
        view,
        focused: true,
    });
    probe.click(view, INPUT.0, INPUT.1);
    probe.wait_for_title(view, "focused")?;
    probe.type_text(view, "abc");
    probe.wait_for_title(view, "typed:abc")?;

    probe.press_key(view, BACKSPACE_KEYSYM, Modifiers::default());
    probe.wait_for_title(view, "typed:ab")?;

    // Select all, then a letter replaces the selection.
    probe.press_key(view, u32::from('a'), CONTROL);
    probe.type_text(view, "z");
    probe.wait_for_title(view, "typed:z")
}

fn scroll(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;
    let title_before = probe.view(view).title.clone();
    let (x, y) = (400., 300.);

    let wheel_steps_down = InputEvent::Scroll {
        x,
        y,
        delta_x: 0.,
        delta_y: -3.,
        precise: false,
        modifiers: Modifiers::default(),
    };
    probe.input(view, wheel_steps_down);

    probe.wait_until("a title that says the page moved down", |probe| {
        let scrolled_to = probe.view(view).title.strip_prefix("scrolled:");
        scrolled_to
            .and_then(|position| position.parse::<u32>().ok())
            .is_some_and(|position| position > 0)
    })?;
    ensure(title_before == "loaded", || {
        format!("title before the scroll was {title_before:?}")
    })
}

fn buttons_and_modifiers(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;

    probe.click_with(view, BUTTON.0, BUTTON.1, PointerButton::Primary, CONTROL);
    probe.wait_for_title(view, "clicked:control")?;

    probe.click_with(
        view,
        BUTTON.0,
        BUTTON.1,
        PointerButton::Secondary,
        Modifiers::default(),
    );
    probe.wait_for_title(view, "context-menu")
}

fn back_and_forward(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;
    let state = probe.view(view);
    ensure(!state.can_go_back && !state.can_go_forward, || {
        "a first page has no history".into()
    })?;

    probe.send(EngineCommand::Load {
        view,
        url: probe.server.url("two.html"),
    });
    probe.wait_until("two.html with a way back", |probe| {
        let state = probe.view(view);
        state.title == "two" && state.can_go_back && !state.can_go_forward
    })?;

    probe.send(EngineCommand::GoBack(view));
    probe.wait_until("page.html with a way forward", |probe| {
        let state = probe.view(view);
        state.title == "loaded" && !state.can_go_back && state.can_go_forward
    })?;

    probe.send(EngineCommand::GoForward(view));
    probe.wait_until("two.html again", |probe| {
        let state = probe.view(view);
        state.title == "two"
            && state.url.ends_with("/two.html")
            && state.can_go_back
            && !state.can_go_forward
    })
}

fn resize_while_loading(probe: &mut Probe) -> Result<(), String> {
    let view = probe.open(VIEW_SIZE, 1.0, probe.server.url("slow/page.html"));
    probe.wait_until("the slow load to start", |probe| {
        probe.view(view).is_loading
    })?;

    probe.send(EngineCommand::Resize {
        view,
        size: SMALLER_SIZE,
    });

    probe.wait_until("the loaded page drawn at the new size", |probe| {
        let state = probe.view(view);
        state.title == "loaded"
            && state.frame_size() == Some((SMALLER_SIZE.width, SMALLER_SIZE.height))
            && state.pixel(RED_BLOCK.0, RED_BLOCK.1) == Some(RED)
    })
}

fn view_without_area(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;
    let no_area = ViewSize {
        width: 0,
        height: 0,
    };

    probe.send(EngineCommand::Resize {
        view,
        size: no_area,
    });
    probe.watch_for(QUIET_TIME);
    probe.send(EngineCommand::Resize {
        view,
        size: SMALLER_SIZE,
    });

    probe.wait_until("a frame of the size given after no area", |probe| {
        probe.view(view).frame_size() == Some((SMALLER_SIZE.width, SMALLER_SIZE.height))
    })?;
    probe.click(view, BUTTON.0, BUTTON.1);
    probe.wait_for_title(view, "clicked")?;
    let crashes = probe.view(view).crashes;
    ensure(crashes == 0, || format!("{crashes} crash(es)"))
}

fn scale(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;
    let size_before = probe.view(view).frame_size();
    ensure(
        size_before == Some((VIEW_SIZE.width, VIEW_SIZE.height)),
        || format!("frame at scale 1 is {size_before:?}"),
    )?;

    probe.send(EngineCommand::SetScale {
        view,
        scale: HIDPI_SCALE,
    });

    probe.wait_until(
        "a frame twice the size with the page drawn twice as large",
        |probe| {
            let state = probe.view(view);
            state.frame_size() == Some((VIEW_SIZE.width * 2, VIEW_SIZE.height * 2))
                && state.pixel(RED_BLOCK.0 * 2, RED_BLOCK.1 * 2) == Some(RED)
        },
    )?;

    // Input stays in logical pixels: the button is where it was.
    probe.click(view, BUTTON.0, BUTTON.1);
    probe.wait_for_title(view, "clicked")
}

fn dark_mode(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;

    probe.send(EngineCommand::SetDarkMode(true));
    probe.wait_for_title(view, "dark:true")?;

    probe.send(EngineCommand::SetDarkMode(false));
    probe.wait_for_title(view, "dark:false")
}

fn two_views(probe: &mut Probe) -> Result<(), String> {
    let page = open_page(probe)?;
    let blue = probe.open(SMALLER_SIZE, HIDPI_SCALE, probe.server.url("two.html"));
    let blue_frame_size = (SMALLER_SIZE.width * 2, SMALLER_SIZE.height * 2);
    probe.wait_until(
        "the second view drawn in its own size and colour",
        |probe| {
            let state = probe.view(blue);
            state.title == "two"
                && state.frame_size() == Some(blue_frame_size)
                && state.pixel(RED_BLOCK.0, RED_BLOCK.1) == Some(BLUE)
        },
    )?;

    let state = probe.view(page);
    ensure(
        state.title == "loaded" && state.pixel(RED_BLOCK.0, RED_BLOCK.1) == Some(RED),
        || {
            format!(
                "the first view changed: title {:?}, frame {:?}",
                state.title,
                state.frame_size()
            )
        },
    )?;
    ensure(
        state.frame_size() == Some((VIEW_SIZE.width, VIEW_SIZE.height)),
        || format!("the first view's frame is {:?}", state.frame_size()),
    )?;

    probe.send(EngineCommand::Load {
        view: page,
        url: probe.server.url("cookie.html?set"),
    });
    probe.wait_for_title(page, "cookie:shared=yes")?;
    probe.send(EngineCommand::Load {
        view: blue,
        url: probe.server.url("cookie.html"),
    });
    probe.wait_for_title(blue, "cookie:shared=yes")
}

fn hidden_view(probe: &mut Probe) -> Result<(), String> {
    let view = probe.open(VIEW_SIZE, 1.0, probe.server.url("animated.html"));
    probe.wait_until("the animation to draw frames", |probe| {
        probe.view(view).frames_taken >= 3
    })?;

    probe.send(EngineCommand::SetVisible {
        view,
        visible: false,
    });
    // Frames already on the way when the view was hidden still arrive.
    probe.watch_for(QUIET_TIME);
    let frames_when_hidden = probe.view(view).frames_taken;
    probe.watch_for(QUIET_TIME);
    let frames_drawn_hidden = probe.view(view).frames_taken - frames_when_hidden;
    ensure(frames_drawn_hidden == 0, || {
        format!("{frames_drawn_hidden} frames drawn while hidden")
    })?;

    probe.send(EngineCommand::SetVisible {
        view,
        visible: true,
    });
    probe.wait_until("frames again once visible", |probe| {
        probe.view(view).frames_taken > frames_when_hidden
    })
}

fn blank_target(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;
    let url_before = probe.view(view).url.clone();

    probe.click(view, BLANK_TARGET_LINK.0, BLANK_TARGET_LINK.1);

    probe.wait_until("an open request", |probe| {
        !probe.view(view).open_requests.is_empty()
    })?;
    probe.watch_for(QUIET_TIME);
    let state = probe.view(view);
    ensure(
        state.open_requests == [probe.server.url("two.html")],
        || format!("open requests: {:?}", state.open_requests),
    )?;
    ensure(state.url == url_before && state.title == "loaded", || {
        format!(
            "the opener moved to {:?} with title {:?}",
            state.url, state.title
        )
    })
}

fn page_icon(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;

    probe.wait_until("the page icon", |probe| probe.view(view).favicon.is_some())?;

    let icon = probe.view(view).favicon.as_ref().expect("waited for it");
    let centre = pixel(icon, ICON_SIZE / 2, ICON_SIZE / 2);
    ensure(
        (icon.width, icon.height) == (ICON_SIZE, ICON_SIZE) && centre == Some(GREEN),
        || {
            format!(
                "icon is {}x{} with centre {centre:?}",
                icon.width, icon.height
            )
        },
    )
}

fn permission(probe: &mut Probe) -> Result<(), String> {
    let view = probe.open(VIEW_SIZE, 1.0, probe.server.url("permission.html"));
    let permission_denied = "geolocation:error:1";
    probe.wait_for_title(view, permission_denied)
}

fn untrusted_certificate(probe: &mut Probe) -> Result<(), String> {
    let server = UntrustedTlsServer::start(&probe.scratch_directory)?;
    let view = probe.open(VIEW_SIZE, 1.0, server.url());

    probe.wait_until("the load to fail and end", |probe| {
        let state = probe.view(view);
        !state.load_failures.is_empty() && !state.is_loading
    })?;

    let (url, reason) = &probe.view(view).load_failures[0];
    println!("     reason given: {reason:?}");
    ensure(*url == server.url(), || {
        format!("the failed address is {url:?}")
    })
}

fn unresolvable_host(probe: &mut Probe) -> Result<(), String> {
    // The .invalid domain is reserved to never resolve, with or without a network.
    let url = "http://no-such-host.invalid/";
    let view = probe.open(VIEW_SIZE, 1.0, url.to_owned());

    // The shell counts on the failed load finishing after its failure is reported, so that the
    // next finished load is a new try.
    probe.wait_until("the load to fail and then end", |probe| {
        let state = probe.view(view);
        let finished_at_failure = state.loads_finished_at_failures.first();
        finished_at_failure.is_some_and(|finished| state.loads_finished > *finished)
            && !state.is_loading
    })?;

    let (failed_url, reason) = &probe.view(view).load_failures[0];
    println!("     reason given: {reason:?}");
    ensure(failed_url == url, || {
        format!("the failed address is {failed_url:?}")
    })
}

fn reload_after_failure(probe: &mut Probe) -> Result<(), String> {
    let url = "http://no-such-host.invalid/again";
    let view = probe.open(VIEW_SIZE, 1.0, url.to_owned());
    // Until the failed load has finished, WPE is still putting up its error page, which would
    // cancel a reload sent sooner.
    probe.wait_until("the load to fail and then end", |probe| {
        let state = probe.view(view);
        let finished_at_failure = state.loads_finished_at_failures.first();
        finished_at_failure.is_some_and(|finished| state.loads_finished > *finished)
            && !state.is_loading
    })?;

    probe.send(EngineCommand::Reload(view));
    probe.wait_until("the reload to fail at the same address", |probe| {
        let state = probe.view(view);
        state.load_failures.len() == 2 && !state.is_loading
    })?;
    let (failed_url, _) = &probe.view(view).load_failures[1];
    ensure(failed_url == url, || {
        format!("the reload went to {failed_url:?}")
    })
}

/// A test profile must never see the user's site data: an engine with other folders starts
/// without the first one's cookie.
#[cfg(target_os = "macos")]
fn profiles_keep_their_own_cookies(probe: &mut Probe) -> Result<(), String> {
    use browser_engine::{Engine, EngineConfig, EngineEvent};

    let view = probe.open(VIEW_SIZE, 1.0, probe.server.url("cookie.html?set"));
    probe.wait_for_title(view, "cookie:shared=yes")?;

    let (sender, events) = std::sync::mpsc::channel();
    let other_profile = probe.scratch_directory.join("other-profile");
    let config = EngineConfig {
        data_directory: other_profile.join("data"),
        cache_directory: other_profile.join("cache"),
    };
    let other_engine = Engine::start(config, move |event| {
        // Nobody listens once the scenario is over.
        let _ = sender.send(event);
    });
    other_engine.send(EngineCommand::Open {
        view,
        size: VIEW_SIZE,
        scale: 1.0,
        url: probe.server.url("cookie.html"),
    });
    let deadline = Instant::now() + Duration::from_secs(20);
    let title = loop {
        let time_left = deadline.saturating_duration_since(Instant::now());
        match crate::probe::next_event(&events, time_left) {
            Some(EngineEvent::Title { title, .. }) if title.starts_with("cookie:") => break title,
            Some(_) => {}
            None => return Err("the other profile's page never set its title".into()),
        }
    };
    other_engine.send(EngineCommand::Close(view));
    ensure(title == "cookie:", || {
        format!("the other profile sees {title:?}")
    })
}

fn killed_web_process(probe: &mut Probe) -> Result<(), String> {
    let view = open_page(probe)?;
    // Only this view is open, so every web process found is its own or a spare one.
    let web_processes: Vec<_> = processes::webkit_helpers()
        .into_iter()
        .filter(|process| process.name == WEB_PROCESS)
        .collect();
    ensure(!web_processes.is_empty(), || {
        "found no web process to kill".into()
    })?;

    web_processes.iter().for_each(processes::kill);

    probe.wait_until("the crash to be reported", |probe| {
        probe.view(view).crashes == 1
    })?;

    let loads_before_reload = probe.view(view).loads_finished;
    probe.send(EngineCommand::Reload(view));
    probe.wait_until("the reloaded page", |probe| {
        let state = probe.view(view);
        state.title == "loaded" && state.loads_finished > loads_before_reload
    })?;
    probe.click(view, BUTTON.0, BUTTON.1);
    probe.wait_for_title(view, "clicked")
}

fn dropped_engine(probe: &mut Probe) -> Result<(), String> {
    let view = probe.open(VIEW_SIZE, 1.0, probe.server.url("cookie.html?set"));
    probe.wait_for_title(view, "cookie:shared=yes")?;
    let helpers_before = processes::webkit_helpers();
    ensure(!helpers_before.is_empty(), || {
        "found no WebKit process before the drop".into()
    })?;

    probe.drop_engine();

    let deadline = Instant::now() + EXIT_TIMEOUT;
    while !processes::webkit_helpers().is_empty() {
        ensure(Instant::now() < deadline, || {
            format!("still running: {:?}", processes::webkit_helpers())
        })?;
        std::thread::sleep(Duration::from_millis(50));
    }

    // The cookie lasts an hour, so it has to be on disk once the engine is gone. SQLite keeps
    // text as it is, which makes the name findable without reading the database.
    let cookie_file = probe.data_directory.join("cookies.sqlite");
    let stored = std::fs::read(&cookie_file)
        .map_err(|error| format!("no cookie file at {cookie_file:?}: {error}"))?;
    let cookie_name = b"shared";
    let is_stored = stored
        .windows(cookie_name.len())
        .any(|bytes| bytes == cookie_name);
    ensure(is_stored, || {
        format!("{cookie_file:?} does not hold the cookie")
    })
}
