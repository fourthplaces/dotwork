//! The workspace on a real disk, with the examples copied into a throwaway root: the gallery's cards,
//! roots the desktop can add and a host can't, `workspace.open` decoding each kind of project (and
//! refusing everything else with the reason), grants for documents outside the roots that a failed
//! open takes back, `workspace.create` for boards, looks and Brushwork books, and
//! `workspace.compile` remixing a real `.dotwork` built from dotwork-export's `glow` fixture.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{copy_dir, examples, glow_dir, spices, text, TempDir};
use dotwork_export::{bundle_from_module_dir, parse_platforms, BuildOptions, Container, PackedBundle, ReadLimits, Runners};
use dotwork_studio::{
    AccessPolicy, BundleContainer, CommandEffect, CompileProgress, EditOrigin, ExpectedRev, FileSystemStore, ManualClock,
    ProjectData, ProjectKind, Rev, Roots, Studio, WorkspaceConfig, WorkspaceHost, CARD_KEYS,
};
use serde_json::{json, Value};

/// A root holding a copy of the examples (five looks and `examples.layerthing`), a native host on
/// it, and room beside the root for things outside it.
struct Space {
    dir: TempDir,
    root: PathBuf,
    host: WorkspaceHost,
}

fn space(label: &str, policy: AccessPolicy) -> Space {
    let dir = TempDir::new(label);
    let root = dir.join("work");
    copy_dir(&examples(), &root);
    let host = WorkspaceHost::local(WorkspaceConfig { roots: vec![root.clone()], policy, blob_root: Some(dir.join("blobs")) });
    Space { dir, root, host }
}

impl Space {
    fn outside(&self, path: &str) -> PathBuf {
        self.dir.join("elsewhere").join(path)
    }

    /// The same disk, roots and policy with the portable JSON loader and no compiler, as a wasm
    /// build has.
    fn portable(&self) -> WorkspaceHost {
        WorkspaceHost::new(self.host.store(), self.host.roots().clone(), self.host.policy(), Arc::new(ManualClock::new(0.0)))
    }
}

fn write(path: &Path, bytes: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// dotwork-export's `glow` fixture compiled for `platforms`.
fn glow(platforms: &str) -> PackedBundle {
    let options = BuildOptions { platforms: parse_platforms(platforms).unwrap(), ..BuildOptions::default() };
    bundle_from_module_dir(&glow_dir(), Some(&spices()), &options, Runners::new()).unwrap().0
}

fn refused(result: Result<impl std::fmt::Debug, dotwork_studio::CommandError>, words: &str) {
    match result {
        Ok(value) => panic!("expected a refusal containing {words:?}, got {value:?}"),
        Err(error) => assert!(error.message.contains(words), "{words:?} not in {:?}", error.message),
    }
}

// MARK: - Gallery and roots

#[test]
fn the_gallery_lists_each_project_once_as_a_card() {
    let s = space("gallery", AccessPolicy::LocalDesktop);
    write(&s.root.join("screen/thumbnail.png"), b"png");
    let cards = s.host.list(None, None).unwrap();
    let seen: Vec<(String, ProjectKind)> = cards.iter().map(|card| (card.title.clone(), card.kind)).collect();
    assert_eq!(cards.len(), 6, "five look folders and one board; boards inside a look folder aren't separate: {seen:?}");
    assert_eq!(cards.iter().filter(|card| card.kind == ProjectKind::Look).count(), 5);

    let mut keys: Vec<&str> = CARD_KEYS.to_vec();
    keys.sort_unstable();
    for card in &cards {
        let json = card.to_json();
        let mut got: Vec<&str> = json.as_object().unwrap().keys().map(String::as_str).collect();
        got.sort_unstable();
        assert_eq!(got, keys, "{json}");
        assert_eq!(json["id"], json["path"]);
        assert!(json["updatedAt"].is_number(), "the disk knows when: {json}");
        assert!(json["tags"].is_array());
    }
    let screen = cards.iter().find(|card| card.path == s.root.join("screen")).unwrap();
    assert_eq!((screen.title.as_str(), screen.kind, screen.tags.as_slice()), ("Screen", ProjectKind::Look, ["metal".to_string()].as_slice()));
    assert_eq!(screen.thumbnail_path.as_deref(), Some(s.root.join("screen/thumbnail.png").as_path()));
    let board = cards.iter().find(|card| card.kind == ProjectKind::Board).unwrap();
    assert_eq!((board.title.as_str(), board.path.clone()), ("examples", s.root.join("examples.layerthing")));
    assert!(board.tags.is_empty() && board.thumbnail_path.is_none());

    let found = s.host.list(None, Some("SCREEN")).unwrap();
    assert!(found.iter().any(|card| card.path == s.root.join("screen")));
    assert!(found.iter().all(|card| card.title.to_lowercase().contains("screen")
        || card.path.file_name().unwrap().to_string_lossy().contains("screen")));
    assert_eq!(s.host.list(Some(ProjectKind::Board), None).unwrap().len(), 1);

    write(&s.root.join("bundles/glow.dotwork"), glow("web").to_bytes(Container::Json).unwrap());
    let reply = s.host.dispatch("workspace.list", &json!({ "kind": "dotwork" })).unwrap();
    assert_eq!(reply["projects"].as_array().unwrap().len(), 1);
    assert_eq!(reply["projects"][0]["title"], "glow");
    refused(s.host.dispatch("workspace.list", &json!({ "kind": "nope" })), "No kind nope");
}

#[test]
fn the_desktop_adds_and_removes_roots_and_a_host_only_removes() {
    let s = space("roots", AccessPolicy::LocalDesktop);
    let more = s.outside("more");
    copy_dir(&examples().join("tide"), &more.join("tide"));
    assert!(s.host.list(Some(ProjectKind::Look), Some("tide")).unwrap().iter().all(|card| !card.path.starts_with(&more)));

    let reply = s.host.dispatch("workspace.roots", &json!({ "add": text(&more) })).unwrap();
    assert_eq!((reply["added"].clone(), reply["editable"].clone()), (json!(true), json!(true)));
    assert!(reply["roots"].as_array().unwrap().contains(&json!(text(&more))));
    assert!(s.host.list(None, None).unwrap().iter().any(|card| card.path == more.join("tide")), "the new root is listed");
    assert_eq!(s.host.dispatch("workspace.roots", &json!({ "add": text(&more) })).unwrap()["added"], json!(false));

    let before = s.host.roots().configured();
    refused(s.host.add_root(&s.outside("missing")), "No folder at");
    refused(s.host.add_root(&s.root.join("examples.layerthing")), "isn't a folder");
    refused(s.host.add_root(Path::new("relative")), "absolute");
    assert_eq!(s.host.roots().configured(), before, "a refused root is taken back");

    let reply = s.host.dispatch("workspace.roots", &json!({ "remove": text(&more) })).unwrap();
    assert_eq!(reply["removed"], json!(true));
    assert_eq!(s.host.store().read(&more.join("tide/look.json")).unwrap_err().kind(), "denied");
    refused(s.host.remove_root(&more), "isn't a root");

    let hosted = space("hosted", AccessPolicy::RootsOnly);
    assert_eq!(hosted.host.roots_json()["editable"], json!(false));
    refused(hosted.host.dispatch("workspace.roots", &json!({ "add": text(&more) })), "set by its host");
    assert!(hosted.host.roots().configured().iter().all(|root| !root.starts_with(&more)));
    hosted.host.remove_root(&hosted.root).unwrap();
    assert!(hosted.host.list(None, None).unwrap().is_empty());
}

// MARK: - Opening

#[test]
fn open_refuses_what_isnt_a_project_and_says_why() {
    let s = space("refuse", AccessPolicy::LocalDesktop);
    let at = |name: &str| s.root.join(name);
    write(&at("garbage.dotwork"), b"not a bundle");
    write(&at("broken.dotwork"), b"PK\x03\x04 not really a zip");
    write(&at("plain.json"), br#"{ "hello": 1 }"#);
    write(&at("notjson.layerthing"), b"{ nope");
    write(&at("nocanvases.layerthing"), br#"{ "format": "layerthing.board", "version": 1 }"#);
    write(&at("wrong.layerthing"), br#"{ "format": "layerthing.look", "canvases": [] }"#);
    write(&at("lookfile.json"), br#"{ "format": "layerthing.look", "name": "x" }"#);
    write(&at("binary.layerthing"), [0xffu8, 0xfe, 0x00]);
    std::fs::create_dir_all(at("empty")).unwrap();

    for (path, words) in [
        ("garbage.dotwork", "Can't open"),
        ("broken.dotwork", "Can't open"),
        ("plain.json", "isn't a board (.layerthing), a look folder"),
        ("notjson.layerthing", "isn't JSON"),
        ("nocanvases.layerthing", "canvases"),
        ("wrong.layerthing", "not a board"),
        ("lookfile.json", "a look is its folder"),
        ("binary.layerthing", "UTF-8 JSON"),
        ("empty", "isn't a board"),
        ("missing.dotwork", "Nothing at"),
    ] {
        refused(s.host.open(&at(path)), words);
    }
    refused(s.host.open(Path::new("relative/board.layerthing")), "absolute");
    let reply = s.host.dispatch("workspace.open", &json!({ "path": text(&at("garbage.dotwork")) }));
    assert!(reply.is_err(), "the command refuses as the method does");
    assert!(s.host.roots().opened().is_empty(), "nothing inside the roots is ever granted");
}

#[test]
fn open_decodes_each_kind_into_its_typed_project() {
    let s = space("decode", AccessPolicy::LocalDesktop);

    let board = s.host.open(&s.root.join("examples.layerthing")).unwrap();
    assert_eq!((board.kind, board.file.clone()), (ProjectKind::Board, s.root.join("examples.layerthing")));
    let ProjectData::Board(decoded) = &board.data else { panic!("not a board") };
    assert_eq!((decoded.canvases.len(), decoded.pages.as_ref().map(Vec::len)), (11, Some(2)));
    let json = board.to_json();
    assert_eq!((json["project"]["canvases"].as_array().unwrap().len(), json["project"]["pages"].as_array().unwrap().len()), (11, 2));
    assert_eq!(json["rev"], json!(Rev::of(&std::fs::read(s.root.join("examples.layerthing")).unwrap()).as_str()));
    assert!(board.granted.is_empty());

    for path in [s.root.join("screen"), s.root.join("screen/look.json")] {
        let look = s.host.open(&path).unwrap();
        assert_eq!((look.kind, look.path.clone(), look.file.clone()), (ProjectKind::Look, s.root.join("screen"), s.root.join("screen/look.json")));
        assert_eq!(look.data.title().as_deref(), Some("Screen"));
        let ProjectData::Look(project) = &look.data else { panic!("not a look") };
        assert!(project.loaded.graph.is_some());
        let json = look.to_json()["project"].clone();
        assert!(json["dials"].as_array().unwrap().contains(&json!("cell")));
        assert_eq!(json["graph"], json!(true));
    }

    s.host.create(ProjectKind::Brushwork, None, "Twin Orbs", &s.root).unwrap();
    for path in [s.root.join("Twin Orbs"), s.root.join("Twin Orbs/book.json")] {
        let book = s.host.open(&path).unwrap();
        assert_eq!((book.kind, book.path.clone()), (ProjectKind::Brushwork, s.root.join("Twin Orbs")));
        assert_eq!(book.data.title().as_deref(), Some("Twin Orbs"));
        let json = book.to_json()["project"].clone();
        assert_eq!((json["scenes"].clone(), json["entities"].as_array().unwrap().len()), (json!(["Scene 1"]), 3));
    }

    let packed = glow("web");
    let json_bytes = packed.to_bytes(Container::Json).unwrap();
    let zip_bytes = packed.to_bytes(Container::Zip).unwrap();
    assert!(json_bytes.starts_with(b"{") && zip_bytes.starts_with(b"PK"));
    write(&s.root.join("glow.dotwork"), &json_bytes);
    write(&s.root.join("glow-zip.dotwork"), &zip_bytes);
    write(&s.root.join("glow-bundle.json"), &json_bytes);
    write(&s.root.join("glow-zip.bin"), &zip_bytes);
    for (name, container) in [
        ("glow.dotwork", BundleContainer::Json),
        ("glow-zip.dotwork", BundleContainer::Zip),
        ("glow-bundle.json", BundleContainer::Json),
        ("glow-zip.bin", BundleContainer::Zip),
    ] {
        let opened = s.host.open(&s.root.join(name)).unwrap_or_else(|error| panic!("{name}: {}", error.message));
        assert_eq!(opened.kind, ProjectKind::Dotwork, "{name}: what is there decides, not the name alone");
        let ProjectData::Dotwork(project) = &opened.data else { panic!("{name}: not a .dotwork") };
        assert_eq!(project.container, container, "{name}");
        assert_eq!(project.bundle.skin_hash, packed.bundle.skin_hash, "{name}");
        assert_eq!(project.assets, packed.assets, "{name}");
        let json = opened.to_json()["project"].clone();
        assert_eq!(json["container"], json!(container.as_str()));
        assert!(json["shaders"].as_array().unwrap().contains(&json!("glow")), "{json}");
    }

    // The portable loader (a wasm build's) reads the JSON form and says what the ZIP form needs.
    let portable = s.portable();
    assert_eq!(portable.loader().name(), "json");
    let opened = portable.open(&s.root.join("glow.dotwork")).unwrap();
    let ProjectData::Dotwork(project) = &opened.data else { panic!("not a .dotwork") };
    assert_eq!(project.bundle.skin_hash, packed.bundle.skin_hash);
    refused(portable.open(&s.root.join("glow-zip.dotwork")), "native loader");

    let reply = s.host.dispatch("workspace.open", &json!({ "path": text(&s.root.join("glow-zip.dotwork")) })).unwrap();
    assert_eq!((reply["kind"].clone(), reply["project"]["container"].clone()), (json!("dotwork"), json!("zip")));
}

#[test]
fn an_open_outside_the_roots_grants_that_project_only_and_a_failed_one_grants_nothing() {
    let s = space("outside", AccessPolicy::LocalDesktop);
    let store = s.host.store();
    copy_dir(&examples().join("screen"), &s.outside("screen"));
    write(&s.outside("notes/secret.txt"), b"secret");
    let board_file = s.outside("boards/b.layerthing");
    write(
        &board_file,
        serde_json::to_vec(&json!({ "format": "layerthing.board", "version": 1, "canvases": [
            { "id": "a", "look": "../screen", "size": [100, 100], "position": [0, 0] },
            { "id": "b", "look": "../notes", "size": [100, 100], "position": [200, 0] },
            { "id": "c", "look": "/", "size": [100, 100], "position": [400, 0] }
        ] }))
        .unwrap(),
    );
    assert_eq!(store.read(&s.outside("screen/look.json")).unwrap_err().kind(), "denied", "nothing outside before an open");

    let opened = s.host.open(&board_file).unwrap();
    assert!(opened.granted.contains(&s.outside("boards")), "{:?}", opened.granted);
    assert!(opened.granted.contains(&s.outside("screen")), "a look the board names: {:?}", opened.granted);
    assert!(!opened.granted.contains(&s.outside("notes")) && !opened.granted.contains(&PathBuf::from("/")));
    assert!(store.read(&s.outside("screen/look.json")).is_ok());
    assert_eq!(store.read(&s.outside("notes/secret.txt")).unwrap_err().kind(), "denied", "a board can't widen access to a folder that isn't a look");
    // Granted folders are readable, not places compile output may go.
    let input = s.root.join("glow.dotwork");
    write(&input, glow("web").to_bytes(Container::Json).unwrap());
    let out = s.outside("boards/out.dotwork");
    refused(s.host.compile(&input, &Value::Null, &out, &ExpectedRev::Absent, &mut |_: &CompileProgress| {}), "inside the workspace's roots");
    assert!(!out.exists());
    s.host.forget(&opened);
    assert!(s.host.roots().opened().is_empty());
    assert_eq!(store.read(&s.outside("screen/look.json")).unwrap_err().kind(), "denied");

    // Failed opens take back what they granted on the way.
    write(&s.outside("garbage.dotwork"), b"garbage");
    write(&s.outside("broken/b.layerthing"), b"{}");
    for path in [s.outside("garbage.dotwork"), s.outside("broken/b.layerthing"), s.outside("notes"), s.outside("nothing-here")] {
        assert!(s.host.open(&path).is_err(), "{}", path.display());
        assert!(s.host.roots().opened().is_empty(), "{} left a grant", path.display());
    }
    assert_eq!(store.read(&s.outside("notes/secret.txt")).unwrap_err().kind(), "denied");

    // A look folder outside: only that folder, until it is closed.
    let (screen, roundabout) = (s.outside("screen"), s.outside("screen/../screen"));
    let mut studio = Studio::new(s.host);
    let reply = studio.open(&screen).unwrap();
    assert_eq!(reply.result["granted"], json!([text(&screen)]));
    assert!(reply.effects.is_empty());
    assert_eq!(studio.projects().len(), 1);
    assert_eq!(studio.project(&roundabout).unwrap().kind, ProjectKind::Look);
    assert!(studio.close_project(&screen));
    assert!(!studio.close_project(&screen));
    assert!(studio.workspace().roots().opened().is_empty());

    // A host that sets its roots opens nothing outside them.
    let hosted = space("outside-hosted", AccessPolicy::RootsOnly);
    copy_dir(&examples().join("screen"), &hosted.outside("screen"));
    refused(hosted.host.open(&hosted.outside("screen")), "Can't use");
    assert!(hosted.host.roots().opened().is_empty());
}

#[test]
fn each_open_holds_its_own_grants_until_it_lets_go() {
    let s = space("grant-lifetime", AccessPolicy::LocalDesktop);
    let store = s.host.store();
    let roots = s.host.roots().clone();
    copy_dir(&examples().join("screen"), &s.outside("screen"));
    let (screen, look_json) = (s.outside("screen"), s.outside("screen/look.json"));
    let board = |folder: &str| {
        let file = s.outside(folder).join("b.layerthing");
        let canvases = json!([{ "id": "a", "look": "../screen", "size": [100, 100], "position": [0, 0] }]);
        write(&file, serde_json::to_vec(&json!({ "format": "layerthing.board", "version": 1, "canvases": canvases })).unwrap());
        file
    };
    let (one, two) = (board("one"), board("two"));
    let bundle = s.outside("bundles/glow.dotwork");
    write(&bundle, glow("web").to_bytes(Container::Json).unwrap());

    // Two boards name the same look: it stays reachable until both have let go of it.
    let first = s.host.open(&one).unwrap();
    let second = s.host.open(&two).unwrap();
    assert!(first.granted.contains(&screen) && second.granted.contains(&screen), "each open holds the look it names");
    s.host.forget(&first);
    assert!(store.read(&look_json).is_ok(), "the second board still holds the look");
    assert_eq!(store.read(&one).unwrap_err().kind(), "denied");
    s.host.forget(&second);
    assert_eq!(store.read(&look_json).unwrap_err().kind(), "denied");
    assert!(roots.opened().is_empty());
    assert_eq!(roots.configured(), std::slice::from_ref(&s.root), "the gallery's roots are never grants");

    // Opening a document again replaces it; the new open holds the file before the earlier one lets
    // go, and closing it once releases everything.
    let mut studio = Studio::new(s.host);
    for _ in 0..2 {
        assert_eq!(studio.open(&bundle).unwrap().result["granted"], json!([text(&bundle)]), "every open holds the file");
        assert!(store.read(&bundle).is_ok());
    }
    assert_eq!(studio.projects().len(), 1);
    // A reopen that fails leaves the open document as it was.
    write(&bundle, b"garbage");
    assert!(studio.open(&bundle).is_err());
    assert!(store.read(&bundle).is_ok(), "the open document still holds its file");
    assert_eq!(studio.projects().len(), 1);
    assert!(studio.close_project(&bundle));
    assert_eq!(store.read(&bundle).unwrap_err().kind(), "denied", "opened twice, closed once: nothing holds it now");
    assert!(roots.opened().is_empty());

    // A look open as a project and named by an open board: closing the project leaves the board's.
    studio.open(&screen).unwrap();
    studio.open(&one).unwrap();
    studio.open(&one).unwrap();
    assert_eq!(studio.boards().len(), 1, "the board already open is shown again");
    assert!(studio.close_project(&screen));
    assert!(store.read(&look_json).is_ok(), "the board still holds its look");
    let board_folder = one.parent().unwrap().to_path_buf();
    assert_eq!(roots.opened(), [board_folder, one.clone(), screen.clone()], "only the board's grants are left");
    assert_eq!(roots.configured().len(), 1);
}

#[test]
fn the_studio_keeps_what_it_opens_typed_and_shows_boards() {
    let s = space("studio", AccessPolicy::LocalDesktop);
    write(&s.root.join("glow.dotwork"), glow("web").to_bytes(Container::Zip).unwrap());
    let board_path = s.root.join("examples.layerthing");
    let mut studio = Studio::new(s.host);

    let reply = studio.call(EditOrigin::Claude, "workspace.open", &json!({ "path": text(&board_path) })).unwrap();
    assert_eq!(reply.effects, [CommandEffect::OpenBoard { path: board_path.clone() }]);
    assert_eq!(reply.result["kind"], json!("board"));
    assert_eq!(reply.result["board"]["canvases"].as_array().map(Vec::len), Some(11), "{}", reply.result["board"]);
    assert_eq!(studio.boards().len(), 1);
    assert_eq!(studio.boards()[0].canvases().len(), 11);
    studio.open(&board_path).unwrap();
    assert_eq!(studio.boards().len(), 1, "the board already open is the one shown");
    assert!(studio.projects().is_empty(), "boards are sessions, not projects");

    studio.open(&s.root.join("screen/look.json")).unwrap();
    studio.call(EditOrigin::Designer, "workspace.open", &json!({ "path": text(&s.root.join("glow.dotwork")) })).unwrap();
    studio.open(&s.root.join("screen")).unwrap();
    let kinds: Vec<ProjectKind> = studio.projects().iter().map(|project| project.kind).collect();
    assert_eq!(kinds, [ProjectKind::Dotwork, ProjectKind::Look], "opening again replaces, never duplicates");
    let Some(ProjectData::Dotwork(bundle)) = studio.project(&s.root.join("glow.dotwork")).map(|project| &project.data) else {
        panic!("the .dotwork isn't kept typed");
    };
    assert_eq!(bundle.container, BundleContainer::Zip);
    refused(studio.call(EditOrigin::Claude, "workspace.open", &json!({ "path": text(&s.root.join("README.md")) })), "isn't JSON");
    assert_eq!(studio.projects().len(), 2);
}

// MARK: - Creating

#[test]
fn create_makes_boards_looks_and_brushwork_books_inside_the_roots() {
    let s = space("create", AccessPolicy::LocalDesktop);
    let root = &s.root;

    let card = s.host.create(ProjectKind::Board, None, "Mood", root).unwrap();
    assert_eq!((card.kind, card.path.clone(), card.title.as_str()), (ProjectKind::Board, root.join("Mood.layerthing"), "Mood"));
    let ProjectData::Board(board) = s.host.open(&card.path).unwrap().data else { panic!("not a board") };
    assert!(board.canvases.is_empty());
    refused(s.host.create(ProjectKind::Board, None, "Mood", root), "already exists");
    assert_eq!(s.host.create(ProjectKind::Board, None, "a/b: c", root).unwrap().path, root.join("a-b- c.layerthing"));

    let look = s.host.create(ProjectKind::Look, None, "Stripes", root).unwrap();
    assert_eq!((look.kind, look.title.as_str(), look.tags.as_slice()), (ProjectKind::Look, "Stripes", ["metal".to_string()].as_slice()));
    let check = s.host.look_check(&root.join("Stripes"));
    assert_eq!(check["ok"], json!(true), "{check}");
    assert!(root.join("Stripes/outputs/metal/look.metal").is_file());
    assert_eq!(s.host.open(&root.join("Stripes")).unwrap().kind, ProjectKind::Look);

    let copy = s.host.create(ProjectKind::Look, Some(&root.join("screen")), "Screen Copy", root).unwrap();
    assert_eq!(copy.title, "Screen Copy");
    assert!(root.join("Screen Copy/graph.json").is_file() && root.join("Screen Copy/README.md").is_file());
    assert_eq!(s.host.look_check(&root.join("Screen Copy"))["name"], json!("Screen Copy"));
    assert_eq!(s.host.look_check(&root.join("screen"))["name"], json!("Screen"), "the template is untouched");
    std::fs::create_dir_all(root.join("plain")).unwrap();
    refused(s.host.create(ProjectKind::Look, Some(&root.join("plain")), "No", root), "isn't a look folder");
    assert!(!root.join("No").exists(), "a refused copy writes nothing");
    refused(s.host.create(ProjectKind::Look, Some(&root.join("screen")), "inner", &root.join("screen")), "into itself");
    refused(s.host.create(ProjectKind::Look, None, "screen", root), "already exists");

    let book = s.host.create(ProjectKind::Brushwork, None, "Twin Orbs", root).unwrap();
    assert_eq!((book.kind, book.title.as_str(), book.path.clone()), (ProjectKind::Brushwork, "Twin Orbs", root.join("Twin Orbs")));
    let again = s.host.create(ProjectKind::Brushwork, Some(&root.join("Twin Orbs")), "Twin Copy", root).unwrap();
    let ProjectData::Brushwork(copied) = s.host.open(&again.path).unwrap().data else { panic!("not a book") };
    assert_eq!((copied.book.name.as_deref(), copied.book.scenes.len()), (Some("Twin Copy"), 1));
    refused(s.host.create(ProjectKind::Brushwork, Some(&root.join("screen")), "No", root), "isn't a Brushwork folder");
    let reply = s.host.dispatch("workspace.create", &json!({ "kind": "brushwork", "title": "Night", "folder": text(root) })).unwrap();
    assert_eq!((reply["kind"].clone(), reply["title"].clone()), (json!("brushwork"), json!("Night")));
    let listed = s.host.list(Some(ProjectKind::Brushwork), None).unwrap();
    assert_eq!(listed.iter().map(|card| card.title.as_str()).collect::<Vec<_>>(), ["Night", "Twin Copy", "Twin Orbs"]);

    refused(s.host.create(ProjectKind::Dotwork, None, "Glow", root), "workspace.compile");
    refused(s.host.create(ProjectKind::Board, None, "Out", &s.outside("")), "outside the workspace's roots");
    refused(s.host.create(ProjectKind::Board, None, "  ", root), "Give a title");
    refused(s.host.create(ProjectKind::Look, None, ".hidden", root), "Give a title");
    refused(s.host.dispatch("workspace.create", &json!({ "kind": "nope", "title": "x", "folder": text(root) })), "Give a kind");
    assert!(!s.outside("").exists() || std::fs::read_dir(s.outside("")).unwrap().next().is_none());
}

// MARK: - Compiling

#[test]
fn compile_remixes_a_dotwork_and_writes_only_through_the_store() {
    let s = space("compile", AccessPolicy::LocalDesktop);
    let input = s.root.join("glow.dotwork");
    write(&input, glow("web").to_bytes(Container::Json).unwrap());
    let out = s.root.join("remix/glow-gain.dotwork");

    let mut steps = Vec::new();
    let reply = s
        .host
        .compile(&input, &json!({ "params": { "gain": 1.2 } }), &out, &ExpectedRev::Absent, &mut |event: &CompileProgress| {
            steps.push(event.step);
        })
        .unwrap();
    assert_eq!(steps, ["read", "compile", "pack", "write"]);
    assert_eq!(reply["progress"].as_array().unwrap().len(), 4);
    assert_eq!((reply["ran"].clone(), reply["kept"].clone()), (json!([]), json!(["shaders"])), "a live param never recompiles");
    assert_eq!((reply["container"].clone(), reply["compiler"].clone()), (json!("json"), json!("dotwork-export")));
    let written = std::fs::read(&out).unwrap();
    assert_eq!(reply["bytes"], json!(written.len()));
    assert_eq!(reply["rev"], json!(Rev::of(&written).as_str()));
    let remixed = PackedBundle::from_bytes(&written, None, ReadLimits::default()).unwrap();
    assert_eq!(remixed.bundle.config.params["main"]["gain"], json!(1.2));
    assert!(remixed.bundle.receipt.is_some() && reply["receipt"].is_object());
    assert_eq!(s.host.open(&out).unwrap().kind, ProjectKind::Dotwork);

    // New targets compile the shaders again, from the bundle's own WGSL.
    let ios = s.root.join("remix/glow-ios.dotwork");
    let reply = s.host.dispatch(
        "workspace.compile",
        &json!({ "input": text(&input), "out": text(&ios), "overrides": { "targets": "web,ios" }, "expectedRev": "absent" }),
    );
    let reply = reply.unwrap();
    assert_eq!(reply["ran"], json!(["shaders"]));
    let ProjectData::Dotwork(project) = s.host.open(&ios).unwrap().data else { panic!("not a .dotwork") };
    assert!(project.bundle.baked.shaders["glow"].targets.metal_msl.is_some());

    // Never over another file unless the caller says which revision it replaces.
    refused(s.host.compile(&input, &Value::Null, &out, &ExpectedRev::Absent, &mut |_: &CompileProgress| {}), "already exists. Nothing was written");
    assert_eq!(std::fs::read(&out).unwrap(), written);
    let stale = ExpectedRev::Is(Rev::of(b"something else"));
    refused(s.host.compile(&input, &Value::Null, &out, &stale, &mut |_: &CompileProgress| {}), "Nothing was written");
    let current = Rev::of(&written);
    let reply = s
        .host
        .dispatch("workspace.compile", &json!({ "input": text(&input), "out": text(&out), "expectedRev": current.as_str() }))
        .unwrap();
    assert_ne!(reply["rev"], json!(current.as_str()), "the plain remix replaced the gain remix");

    let outside_out = s.outside("glow.dotwork");
    for (overrides, target, words) in [
        (json!({}), outside_out.clone(), "inside the workspace's roots"),
        (json!({}), input.clone(), "another file than input"),
        (json!({}), s.root.join("remix/x.json"), "out must be a .dotwork"),
        (json!({ "colour": 1 }), s.root.join("remix/bad.dotwork"), "No override \"colour\""),
        (json!({ "params": "loud" }), s.root.join("remix/bad.dotwork"), "overrides.params must be an object"),
        (json!({ "targets": "web,tvos" }), s.root.join("remix/bad.dotwork"), "tvos"),
        (json!({ "params": { "gain": 99 } }), s.root.join("remix/bad.dotwork"), "Can't compile"),
    ] {
        refused(s.host.compile(&input, &overrides, &target, &ExpectedRev::Absent, &mut |_: &CompileProgress| {}), words);
        assert!(!target.exists() || target == input, "{} was written", target.display());
    }

    // A slot's file is read through the store, so it can't come from outside the roots.
    write(&s.outside("photo.png"), b"\x89PNG");
    let slot = json!({ "slots": { "photo": { "path": text(&s.outside("photo.png")), "mimeType": "image/png" } } });
    let result = s.host.compile(&input, &slot, &s.root.join("remix/slot.dotwork"), &ExpectedRev::Absent, &mut |_: &CompileProgress| {});
    refused(result, "Can't use");
    assert!(!s.root.join("remix/slot.dotwork").exists());

    // Input that isn't a .dotwork, or that the store won't read.
    refused(s.host.compile(&s.root.join("screen"), &Value::Null, &s.root.join("remix/screen.dotwork"), &ExpectedRev::Absent, &mut |_: &CompileProgress| {}), "remixes a .dotwork");
    write(&s.outside("far.dotwork"), glow("web").to_bytes(Container::Json).unwrap());
    assert!(s.host.compile(&s.outside("far.dotwork"), &Value::Null, &s.root.join("remix/far.dotwork"), &ExpectedRev::Absent, &mut |_: &CompileProgress| {}).is_err());

    // A build without a compiler says so instead of pretending.
    refused(s.portable().compile(&input, &Value::Null, &s.root.join("remix/p.dotwork"), &ExpectedRev::Absent, &mut |_: &CompileProgress| {}), "needs a compiler");
    refused(s.portable().dispatch("workspace.compile", &json!({ "input": text(&input), "out": text(&s.root.join("remix/p.dotwork")) })), "needs a compiler");
}

#[test]
fn the_portable_store_and_host_agree_with_the_disk() {
    // The same host over a memory store (what the wasm build uses) opens and lists the same way.
    let roots = Roots::new([PathBuf::from("/work")]);
    let memory = Arc::new(dotwork_studio::MemoryStore::new(roots.clone(), AccessPolicy::RootsOnly));
    common::seed(&memory, &examples(), Path::new("/work"));
    let host = WorkspaceHost::new(memory, roots, AccessPolicy::RootsOnly, Arc::new(ManualClock::new(5.0)));
    let cards = host.list(None, None).unwrap();
    assert_eq!(cards.len(), 6);
    assert_eq!(host.open(Path::new("/work/screen")).unwrap().data.title().as_deref(), Some("Screen"));
    let card = host.create(ProjectKind::Brushwork, None, "Twin Orbs", Path::new("/work")).unwrap();
    assert_eq!(card.path, PathBuf::from("/work/Twin Orbs"));
    assert_eq!(host.open(&card.path).unwrap().kind, ProjectKind::Brushwork);
    refused(host.open(Path::new("/elsewhere/x.layerthing")), "");
    assert!(host.compiler().is_none());

    // And a disk store built by hand behaves as `WorkspaceHost::local`'s.
    let dir = TempDir::new("by-hand");
    let root = dir.join("work");
    copy_dir(&examples().join("pop"), &root.join("pop"));
    let roots = Roots::new([root.clone()]);
    let store = FileSystemStore::new(roots.clone(), dir.join("blobs"), AccessPolicy::RootsOnly);
    let host = WorkspaceHost::new(Arc::new(store), roots, AccessPolicy::RootsOnly, Arc::new(ManualClock::new(0.0))).with_native_export();
    assert_eq!(host.list(None, None).unwrap().len(), 1);
    assert_eq!(host.loader().name(), "dotwork-export");
    assert_eq!(host.compiler().map(|compiler| compiler.name()), Some("dotwork-export"));
}

#[test]
fn single_file_zip_layerthing_opens_edits_saves_and_reopens_with_embedded_skins() {
    let s = space("zip-layerthing", AccessPolicy::LocalDesktop);
    let project_path = s.outside("Studio.layerthing");
    std::fs::create_dir_all(project_path.parent().unwrap()).unwrap();

    // Build a self-contained single-file ZIP `.layerthing` project outside workspace roots
    // (simulating a designer double-clicking a `.layerthing` file anywhere on macOS/Windows/Linux).
    let mut c1 = dotwork_schema::CanvasSpec::new("c1", vec![1080.0, 1080.0], vec![0.0, 0.0]);
    c1.name = Some("Currents Hero".into());
    c1.page = Some("p1".into());
    c1.look = Some("bundle:currents".into());
    let mut board = dotwork_schema::Board::new(vec![c1], None);
    board.pages = Some(vec![
        dotwork_schema::PageSpec::new("p1", "Hero"),
        dotwork_schema::PageSpec::new("p2", "Explorations"),
    ]);
    board.page = Some("p1".into());

    let mut archive = dotwork_export::BoardArchive::new(board);
    archive.preview_png = Some(vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 99]);
    archive
        .insert_skin_file(
            "currents",
            "look.json",
            br#"{
              "name": "Currents",
              "outputs": [{ "kind": "metal", "entry": "look.metal" }],
              "dials": [{ "id": "flow", "type": "number", "min": 0, "max": 100, "default": 31 }]
            }"#
            .to_vec(),
        )
        .unwrap();
    archive
        .insert_asset("paper.png", vec![1, 2, 3, 4])
        .unwrap();
    archive.save_to_path(&project_path).unwrap();

    // Opening via WorkspaceHost recognizes it as a Board (not a .dotwork deliverable) and loads the embedded skin.
    let opened = s.host.open(&project_path).unwrap();
    assert_eq!(opened.kind, ProjectKind::Board);
    assert!(opened.board_package.is_some());

    let mut session = s.host.open_board(&project_path).unwrap();
    assert!(session.is_archive());
    assert_eq!(session.pages().len(), 2);
    assert_eq!(session.preview_png(), archive.preview_png.as_deref());
    let canvas = session.canvas("c1").unwrap();
    assert!(canvas.look().is_some(), "embedded bundle:currents look should load without external folders");
    assert_eq!(canvas.values().get("flow").and_then(Value::as_f64), Some(31.0));

    // Edit a dial and save back — the file remains a valid ZIP `.layerthing` archive preserving embedded files.
    let mut edits = serde_json::Map::new();
    edits.insert("flow".into(), json!(64));
    session.set_dials("c1", &edits, dotwork_studio::EditOrigin::Designer).unwrap();
    session.save().unwrap();

    let saved_bytes = std::fs::read(&project_path).unwrap();
    assert!(dotwork_export::is_board_archive(&saved_bytes));
    assert_eq!(
        dotwork_export::read_board_preview(&saved_bytes, dotwork_export::ReadLimits::default()).unwrap(),
        archive.preview_png
    );

    // Reopen and verify the updated dial, pages, preview, and embedded assets survived intact.
    let reopened = s.host.open_board(&project_path).unwrap();
    assert_eq!(reopened.canvas("c1").unwrap().values().get("flow").and_then(Value::as_f64), Some(64.0));
    assert_eq!(reopened.embedded_files().get("assets/paper.png"), Some(&vec![1, 2, 3, 4]));
    assert_eq!(reopened.pages().len(), 2);
}
