//! Tiny offline icon and landscape set drawn specifically for the dashboard.
use maud::{Markup, PreEscaped};
use std::fmt::Write;
pub fn icon(n: &str) -> Markup {
    let d=match n {
        "grid"=>"M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
        "list"=>"M4 5h1M9 5h11M4 12h1M9 12h11M4 19h1M9 19h11",
        "out"=>"M14 4h6v6m0-6-10 10M10 5H5v14h14v-5",
        "home"=>"M3 4h7v7H3zM14 4h7v4h-7zM3 15h7v6H3zM14 12h7v9h-7z",
        "room"=>"M3 7.5 12 3l9 4.5L12 12zM3 12l9 4.5 9-4.5M3 16.5l9 4.5 9-4.5",
        "world"=>"M21 12a9 9 0 1 0-18 0 9 9 0 1 0 18 0M3 12h18M12 3Q4 12 12 21Q20 12 12 3",
        "gear"=>"M9 5 10 2.8h4L15 5l2 .9 2.4-.6 2 3.5-1.8 1.9v2.5l1.8 2-2 3.5-2.4-.6-2 .9-1 2.2h-4L9 19l-2-.9-2.4.6-2-3.5 1.8-2v-2.5L2.6 8.8l2-3.5 2.4.6zM15.3 12a3.3 3.3 0 1 0-6.6 0 3.3 3.3 0 0 0 6.6 0",
        "tune"=>"M3 6h5m4 0h9M3 12h11m4 0h3M3 18h3m4 0h11M8 4h4v4H8zM14 10h4v4h-4zM6 16h4v4H6z",
        "mods"=>"M9 4h-5v5a3 3 0 1 1 0 6v5h5a3 3 0 1 1 6 0h5v-5a3 3 0 1 0 0-6V4h-5a3 3 0 1 0-6 0z",
        "users"=>"M14.5 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0M3 20v-1c0-6 15-6 15 0v1M17 4q5 4 0 8m2 3q3 1 3 5",
        "backup"=>"M3 6v5h5M3.2 11A9 9 0 1 1 6 18M12 7v5l3 2",
        "logs"=>"M3 4h18v16H3zM7 9l3 3-3 3m6 0h4",
        "shield"=>"m12 2 8 3v6q0 7-8 11-8-4-8-11V5zM8 12l3 3 5-6",
        "cpu"=>"M6 6h12v12H6zM9 9h6v6H9zM9 3v3m6-3v3M9 18v3m6-3v3M3 9h3m-3 6h3M18 9h3m-3 6h3",
        "ram"=>"M3 6h18v12H3zM7 10v3m5-3v3m5-3v3M7 18v2m5-2v2m5-2v2",
        "clock"=>"M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 7v5l4 2",
        "play"=>"M6 4l13 8-13 8z",
        "stop"=>"M5 5h14v14H5z",
        "refresh"=>"M3 11a9 9 0 0 1 15-6l3 3M21 3v5h-5m5 5a9 9 0 0 1-15 6l-3-3m0 5v-5h5",
        "save"=>"M4 3h13l4 4v14H3V3zM8 3v6h8V3M8 21v-7h8v7",
        "plus"=>"M12 5v14M5 12h14",
        "x"=>"M6 6l12 12M18 6 6 18",
        "check"=>"M4 12l5 5 11-11",
        "down"=>"M6 9l6 6 6-6",
        "right"=>"M9 5l7 7-7 7",
        "up"=>"M6 15l6-6 6 6",
        "arrow"=>"M4 12h16m-7-7 7 7-7 7",
        "archive"=>"M3 4h18v4H3zM5 8v12h14V8M10 12h4",
        "copy"=>"M9 9h11v12H9zM5 15H3V3h11v2",
        "code"=>"M8 7l-5 5 5 5m8-10 5 5-5 5m-3-14-3 18",
        "download"=>"M12 3v12m-5-5 5 5 5-5M4 15v5h16v-5",
        "upload"=>"M12 15V3m-5 5 5-5 5 5M4 15v5h16v-5",
        "warn"=>"M12 3 2 20h20zM12 9v4m0 3v.2",
        "info"=>"M21 12a9 9 0 1 0-18 0 9 9 0 1 0 18 0M12 11v6m0-10v.1",
        "key"=>"M13 9a5 5 0 1 1 2 4L7 21H3v-4l8-8zm4-2v.2",
        "machine"=>"M3 4h18v6H3zM3 14h18v6H3zM7 7h.2M7 17h.2",
        "logout"=>"M11 4H4v16h7m-1-8h11m-5-5 5 5-5 5",
        "bell"=>"M5 17h14q-2-3-2-8a5 5 0 0 0-10 0q0 5-2 8M10 20q2 2 4 0",
        "broadcast"=>"M4 9h5l11-5v14L9 13H4zM9 9v4l2 6H7l-2-6",
        "edit"=>"M4 16 16 4l4 4L8 20H4zM14 6l4 4",
        "trash"=>"M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15m-7 4v7m4-7v7",
        "tree"=>"M12 2 5 12h3l-4 6h16l-4-6h3zM12 18v4",
        "cave"=>"M2 19 8 6l4-3 4 4 6 12h-6l-2-5-2-2-2 2-2 5z",
        "menu"=>"M4 6h16M4 12h16M4 18h16",
        "search"=>"M17 10a7 7 0 1 0-14 0 7 7 0 1 0 14 0M15 15l6 6",
        "dot"=>"M15 12a3 3 0 1 0-6 0 3 3 0 1 0 6 0",
        _=>"M12 4v16M4 12h16"
    };
    PreEscaped(format!(
        r#"<svg class="ico" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="{d}"/></svg>"#
    ))
}
fn tree(x: i32, y: i32, h: i32, color: &str, o: &mut String) {
    let s = h as f32 / 100.;
    let _ = write!(
        o,
        r#"<path transform="translate({x} {y}) scale({s})" fill="{color}" d="M0-100l-12 32 6-2-13 22 10-2-16 24 12-3-18 25 28-4v12h6V-8l26 4-18-25 12 3-15-24 10 2-13-22 6 2Z"/>"#
    );
}
pub fn landscape(cave: bool) -> Markup {
    let mut out = String::from(
        r#"<svg aria-hidden="true" class="land" viewBox="0 0 580 164" preserveAspectRatio="xMidYMid slice">"#,
    );
    if !cave {
        out.push_str(r##"<defs><linearGradient id="warm" x2="0" y2="1"><stop stop-color="#84bdb1"/><stop offset=".62" stop-color="#f7e7b7"/><stop offset="1" stop-color="#e49e65"/></linearGradient><radialGradient id="sun"><stop stop-color="#ffefac"/><stop offset="1" stop-color="#ffeaab" stop-opacity="0"/></radialGradient></defs>
        <path fill="url(#warm)" d="M0 0h580v164H0z"/><circle cx="359" cy="68" r="125" fill="url(#sun)"/><circle cx="359" cy="68" r="32" fill="#fff4c8"/>
        <path d="M49 37h163l-23-4q-9-12-31-3-33-27-66-1l-18 2zm344-9h111q-41-7-42-12-27-14-47 7zm-80 23h121l-46-3q-6-5-21-2z" fill="#f7f4d6" opacity=".46"/>
        <path fill="#9fba9e" d="M0 30l85 36 49-13 38 15 47-22 70 32 31-7 55 18 75-35 40 19 50-26 40 6v111H0z"/>
        <path fill="#709b86" d="M0 65l110-11 60 35 34-7 77 19 47-14 61 8 77-23 34 8 80-15v102H0z"/>
        <path fill="#4e897b" d="M0 94q83-24 169 8t210 5l95-25 106 9v72H0Z"/>
        <path fill="#94bfaa" d="M90 110h395l65 54H0z"/><path fill="#ebdaaa" d="M311 110h91l-56 4 38 4-43 1 39 5h-61l36-5-31-2 23-3z"/>
        <path d="M240 35q6-2 11 4 3-8 11-9m-35 19q4-1 9 3 2-6 8-7m22 0q5-2 10 2 2-5 8-6" fill="none" stroke="#435e55" stroke-width="1.8" stroke-linecap="round"/>"##);
        for i in 0..61 {
            let x = i * 10;
            let dist = (x - 337i32).abs();
            if dist > 65 {
                let y = 119 - (dist / 16);
                tree(x, y, 12 + (i * 17 % 27), "#437e70", &mut out)
            }
        }
        out.push_str(r##"<path fill="#31665a" d="M0 98l102-9 118 19 62 13-81 9-201 27zM580 78l-71 17-78 21 149 8z"/><path fill="#183e38" d="M0 116q93 5 182 23l61 13q26 2 72 0c56-8 94-24 159-24l106-16v52H0z"/>"##);
        for (x, y, h) in [
            (3, 132, 137),
            (28, 130, 74),
            (57, 125, 109),
            (91, 124, 60),
            (141, 128, 63),
            (193, 135, 43),
            (217, 143, 50),
            (447, 139, 55),
            (490, 137, 88),
            (519, 131, 61),
            (555, 142, 132),
            (576, 136, 98),
        ] {
            tree(x, y, h, "#205246", &mut out)
        }
        out.push_str(r##"<path fill="#153c33" d="M0 137q70-7 140 5l208 22H0zm366 27q132-48 214-38v38z"/><path fill="#efb970" d="M365 148l33-41 36 35-29 4z"/><path fill="#a46546" d="M365 148l33-41 7 39z"/><path fill="#25443a" d="M376 147l21-31-4 31z"/><path fill="#e59957" d="M334 149q-11-8 1-17l1 6 5-11q13 17-1 22z"/><path fill="#ffdc8f" d="M337 148l2-11 4 11z"/><path d="m329 153 19-6m-18 0 17 6" stroke="#754f36" stroke-width="3" stroke-linecap="round"/>"##);
        for (x, y, h) in [
            (16, 165, 128),
            (82, 168, 105),
            (119, 162, 80),
            (163, 170, 53),
            (473, 166, 83),
            (535, 174, 161),
            (575, 155, 119),
        ] {
            tree(x, y, h, "#143c35", &mut out)
        }
    } else {
        out.push_str(r##"<defs><radialGradient id="moon" cx=".58" cy=".54" r=".65"><stop stop-color="#9adbd0"/><stop offset=".34" stop-color="#5b98a9"/><stop offset=".74" stop-color="#3d527d"/><stop offset="1" stop-color="#2a365c"/></radialGradient><linearGradient id="water" x2="0" y2="1"><stop stop-color="#85d8ce"/><stop offset="1" stop-color="#243456"/></linearGradient></defs>
        <path fill="url(#moon)" d="M0 0h580v164H0z"/>
        <path fill="#def9e8" opacity=".16" d="M365 0 189 164h91L406 0zm60 0L299 164h27L440 0z"/>
        <path fill="#3d6888" d="M0 0h320l-13 37-7-20-20 61-11-32-19 31-5-25-30 13-39 45 130 2 8-21 5 17 12 5 10-46 8 44 28-9 13-49 8 45 40-62-4 80h146v48H0z"/>
        <path fill="#395578" d="M260 0q-40 44-23 79l39 20 5 17H0V0zm320 0H440l20 59-25 41-56 14 201 9z"/>
        <path fill="url(#water)" d="M170 111h362l48 53H0z"/><path fill="#b3dfda" opacity=".72" d="M277 117h120l-74 4h58l-17 3-54 1 26 4-61-3 45-5zm-3 24h84l-41-2z"/>
        <path fill="#29395f" d="M0 0h195l-3 16 29 12-30 70 75 25-178 24H0zm580 0H445l-39 13-16 36-9-34-76-15h275l-87 48-18 41-37 24 142 20z"/>
        <path fill="#1b2949" d="M0 0h317l-46 14-14 29-5-23-53 5-14 47-11-35-25 19-12 43 20 24 72 19 78 22H0zm580 0H420l21 23 8 35 10-26 34 26-9 56-84 27-63 23h243z"/>
        <path fill="#141f39" d="M0 0h114L70 36l26 67 41 24 58 13 55 24H0zm580 0h-32l-18 48 19 41-41 34-59 14-72 27h203z"/>"##);
        for i in 0..46 {
            let x = 104 + (i * 173 % 384);
            let y = 18 + (i * 41 % 108);
            let rad = if i % 3 == 0 { "1.7" } else { "0.9" };
            let _ = write!(
                out,
                r##"<circle cx="{x}" cy="{y}" r="{rad}" fill="#d0eee1" opacity=".77"/>"##
            );
        }
        for (x, y, h, a) in [
            (144, 143, 44, -24),
            (159, 145, 70, 7),
            (176, 145, 37, 27),
            (421, 158, 35, -21),
            (447, 158, 58, -8),
            (466, 154, 79, 12),
            (473, 153, 41, 30),
            (497, 158, 34, 22),
            (205, 161, 25, 9),
        ] {
            let s = h as f32 / 70.;
            let _ = write!(
                out,
                r##"<g transform="translate({x} {y}) rotate({a}) scale({s})"><path fill="#4db1b5" d="M-11 0l-2-46 13-24 14 28-5 42z"/><path fill="#92e4db" d="M-11 0l-2-46 13-24 1 24-4 46z"/><path fill="#d1faec" d="M-13-46l13-24 1 24z"/><path fill="#408aa3" d="M1-46L0-70l14 28-5 42-12 0z"/></g>"##
            );
        }
        out.push_str(r##"<path fill="#101c32" d="m0 110 90 17 28 12 42-1 32 14 44 6 19 6H0zm372 54 64-17 33 4 54-17 57-35v65z"/><path d="M280 53q4-3 10 4 2-7 9-10m40 23q5-1 8 3 6-6 11-4" stroke="#244161" stroke-width="2" fill="none"/>"##);
    }
    out.push_str("</svg>");
    PreEscaped(out)
}
