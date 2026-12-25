//! The songs of a folder: every `.mp3` in it and in the folders inside it, and what each is called. The name comes from
//! the file's own tags, else from the file name (`Artist - Title.mp3`, or `artist-title.mp3`), else from its folder.
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Songs taken from the folder.
pub const MAX_SONGS: usize = 500;
const DEPTH: usize = 4;
/// A name longer than this is cut (the screen's rows are shorter).
const MAX_NAME: usize = 80;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Name {
    pub artist: String,
    pub title: String,
    pub album: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    pub path: PathBuf,
    /// The path inside the folder, `/` between folders: what the song is remembered by.
    pub key: String,
    /// From the file's tags, when they have a title.
    pub tags: Option<Name>,
    /// From the file name.
    pub file: Name,
}

/// What a folder holds.
#[derive(Clone, Debug, Default)]
pub struct Library {
    pub songs: Vec<Song>,
    /// Sound files that are not MP3 (they are not played).
    pub other: Vec<String>,
}

/// The folder's songs, by artist and title.
pub fn scan(folder: &Path) -> Library {
    let mut library = Library::default();
    walk(folder, folder, 0, &mut library);
    library.songs.sort_by_cached_key(|s| {
        let n = s.tags.as_ref().unwrap_or(&s.file);
        (n.artist.to_lowercase(), n.album.to_lowercase(), n.title.to_lowercase(), s.key.clone())
    });
    library
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Library) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<(PathBuf, bool)> = entries.flatten().map(|e| (e.path(), e.file_type().is_ok_and(|t| t.is_dir()))).collect();
    paths.sort();
    for (path, folder) in paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        // Hidden files; macOS leaves `._song.mp3` beside each song it copies.
        if name.starts_with('.') {
            continue;
        }
        if folder {
            if depth < DEPTH {
                walk(root, &path, depth + 1, out);
            }
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext != "mp3" {
            if ["m4a", "aac", "flac", "ogg", "opus", "wav", "wma", "aif", "aiff"].contains(&ext.as_str()) {
                out.other.push(name.to_owned());
            }
            continue;
        }
        if out.songs.len() >= MAX_SONGS {
            return;
        }
        let key = path.strip_prefix(root).unwrap_or(&path).components().filter_map(|c| c.as_os_str().to_str()).collect::<Vec<_>>().join("/");
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
        let parent = (depth > 0).then(|| dir.file_name().and_then(|n| n.to_str())).flatten();
        let file = from_file_name(stem, parent);
        let tags = read_tags(&path);
        out.songs.push(Song { key, tags, file, path });
    }
}

/// A song's name from its file name; `folder`: the folder it is in, when that is not the music folder itself.
pub fn from_file_name(stem: &str, folder: Option<&str>) -> Name {
    // Without spaces, `_` (and `-` past the artist) stand for them.
    let spaced = stem.contains(' ');
    let words = |s: &str| tidy(&if spaced { s.to_owned() } else { s.replace(['_', '-'], " ") });
    let is_number = |s: &str| !s.trim().is_empty() && s.trim().len() <= 3 && s.trim().bytes().all(|b| b.is_ascii_digit());
    let separator = if stem.contains(" - ") { Some(" - ") } else if !spaced && stem.contains('-') { Some("-") } else { None };
    let mut rest = stem;
    // `01 - Title`, `01. Title`, `01 Title` inside an album's folder.
    if let Some((number, after)) = separator.and_then(|s| rest.split_once(s)) {
        if is_number(number) && !after.trim().is_empty() {
            rest = after;
        }
    }
    if let Some((number, after)) = rest.split_once(". ").or_else(|| folder.and(rest.split_once(' '))) {
        if is_number(number) && !after.trim().is_empty() {
            rest = after;
        }
    }
    let (artist, title) = match separator.and_then(|s| rest.split_once(s)) {
        Some((a, t)) if !a.trim().is_empty() && !t.trim().is_empty() => (words(a), words(t)),
        _ => (tidy(folder.unwrap_or("")), words(rest)),
    };
    Name { artist, title: if title.is_empty() { tidy(stem) } else { title }, album: String::new() }
}

/// One line, single spaces, not longer than a row can use.
fn tidy(s: &str) -> String {
    let line: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    line.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NAME).collect()
}

/// The title, artist and album of an MP3's tags (ID3v2, else ID3v1). Pictures are passed over, never loaded.
pub fn read_tags(path: &Path) -> Option<Name> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut name = Name::default();
    id3v2(&mut f, &mut name);
    if name.title.is_empty() {
        let mut v1 = Name::default();
        id3v1(&mut f, &mut v1);
        if !v1.title.is_empty() {
            name = v1;
        }
    }
    (!name.title.is_empty()).then_some(name)
}

fn id3v2(f: &mut std::fs::File, name: &mut Name) -> Option<()> {
    let mut head = [0u8; 10];
    f.read_exact(&mut head).ok()?;
    let end = crate::mp3::tag_size(&head);
    if end == 0 {
        return None;
    }
    let (version, unsync) = (head[3], head[5] & 0x80 != 0);
    let synchsafe = |b: &[u8]| b.iter().fold(0u64, |n, x| n << 7 | u64::from(x & 0x7F));
    let plain = |b: &[u8]| b.iter().fold(0u64, |n, x| n << 8 | u64::from(*x));
    let mut at = 10u64;
    if head[5] & 0x40 != 0 && version >= 3 {
        let mut b = [0u8; 4];
        f.read_exact(&mut b).ok()?;
        at += if version == 4 { synchsafe(&b) } else { 4 + plain(&b) };
    }
    let header = if version == 2 { 6u64 } else { 10 };
    while at + header < end {
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut h = [0u8; 10];
        f.read_exact(&mut h[..header as usize]).ok()?;
        if h[0] == 0 {
            break;
        }
        let (id, size, compressed) = match version {
            2 => (&h[..3], plain(&h[3..6]), false),
            3 => (&h[..4], plain(&h[4..8]), h[9] & 0xC0 != 0),
            _ => (&h[..4], synchsafe(&h[4..8]), h[9] & 0x0C != 0),
        };
        let data_length = if version == 4 && h[9] & 1 != 0 { 4 } else { 0 };
        at += header + size;
        if at > end {
            break;
        }
        let field = match id {
            b"TIT2" | b"TT2" => &mut name.title,
            b"TPE1" | b"TP1" => &mut name.artist,
            b"TALB" | b"TAL" => &mut name.album,
            _ => continue,
        };
        if compressed || size <= data_length || size > 4096 || !field.is_empty() {
            continue;
        }
        let mut text = vec![0u8; size as usize];
        f.read_exact(&mut text).ok()?;
        let mut text = text.split_off(data_length as usize);
        if unsync || (version == 4 && h[9] & 2 != 0) {
            // `FF 00` stands for `FF`.
            let mut after_ff = false;
            text.retain(|&b| {
                let drop = after_ff && b == 0;
                after_ff = b == 0xFF;
                !drop
            });
        }
        *field = tidy(&decode_text(&text));
    }
    Some(())
}

/// A text frame: its encoding byte, then the text (the first of several).
fn decode_text(b: &[u8]) -> String {
    let Some((&encoding, b)) = b.split_first() else { return String::new() };
    match encoding {
        1 | 2 => {
            let little = encoding == 1 && !b.starts_with(&[0xFE, 0xFF]);
            let units: Vec<u16> = b.chunks_exact(2).map(|c| if little { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
                .skip_while(|&u| u == 0xFEFF).take_while(|&u| u != 0).collect();
            String::from_utf16_lossy(&units)
        }
        _ => {
            let b = &b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())];
            // Many programs write UTF-8 and call it Latin-1.
            std::str::from_utf8(b).map_or_else(|_| b.iter().map(|&c| char::from(c)).collect(), str::to_owned)
        }
    }
}

fn id3v1(f: &mut std::fs::File, name: &mut Name) -> Option<()> {
    let mut b = [0u8; 128];
    f.seek(SeekFrom::End(-128)).ok()?;
    f.read_exact(&mut b).ok()?;
    if &b[..3] != b"TAG" {
        return None;
    }
    let text = |r: std::ops::Range<usize>| {
        let b = &b[r];
        let mut field = vec![0u8];
        field.extend_from_slice(b);
        tidy(&decode_text(&field))
    };
    *name = Name { title: text(3..33), artist: text(33..63), album: text(63..93) };
    Some(())
}

/// The songs the game knew when it last ran and which are turned off: a line per song, `on ` or `off `, then its key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known(pub Vec<(String, bool)>);

impl Known {
    pub fn parse(text: &str) -> Self {
        Self(text.lines().filter_map(|l| {
            let (state, key) = l.trim_end_matches('\r').split_once(' ')?;
            Some((key.to_owned(), state == "on"))
        }).collect())
    }

    pub fn text(&self) -> String {
        self.0.iter().map(|(k, on)| format!("{} {k}\n", if *on { "on" } else { "off" })).collect()
    }

    /// Whether a song plays, when it was there before (None: a new one).
    pub fn on(&self, key: &str) -> Option<bool> {
        self.0.iter().find(|(k, _)| k == key).map(|k| k.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(stem: &str, folder: Option<&str>) -> (String, String) {
        let n = from_file_name(stem, folder);
        (n.artist, n.title)
    }

    fn pair(a: &str, t: &str) -> (String, String) {
        (a.to_owned(), t.to_owned())
    }

    #[test]
    fn a_file_name_gives_the_artist_and_the_title() {
        assert_eq!(name("=LOVE - lian hasimemasita", None), pair("=LOVE", "lian hasimemasita"));
        assert_eq!(name("=love-lian-hasimemasita", None), pair("=love", "lian hasimemasita"));
        assert_eq!(name("03 - Some Band - A Song", None), pair("Some Band", "A Song"));
        assert_eq!(name("03 - A Song", Some("Some Band")), pair("Some Band", "A Song"));
        assert_eq!(name("03. A Song", Some("Some Band")), pair("Some Band", "A Song"));
        assert_eq!(name("03 A Song", Some("Some Band")), pair("Some Band", "A Song"));
        assert_eq!(name("Just a semi-long title", None), pair("", "Just a semi-long title"));
        assert_eq!(name("99 Problems", None), pair("", "99 Problems"));
        assert_eq!(name("some_song", None), pair("", "some song"));
        assert_eq!(name("1999", None), pair("", "1999"));
        assert_eq!(name("-", None), pair("", "-"));
    }

    fn frame(id: &str, text: &[u8]) -> Vec<u8> {
        let mut f = id.as_bytes().to_vec();
        f.extend_from_slice(&(text.len() as u32).to_be_bytes());
        f.extend_from_slice(&[0, 0]);
        f.extend_from_slice(text);
        f
    }

    fn tagged(frames: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = frames.concat();
        let n = body.len() as u32;
        let mut file = vec![b'I', b'D', b'3', 3, 0, 0];
        file.extend([21, 14, 7, 0].map(|s| (n >> s & 0x7F) as u8));
        file.extend(body);
        file
    }

    #[test]
    fn tags_are_read_past_a_large_picture_and_the_folder_is_listed() {
        let dir = std::env::temp_dir().join(format!("vita-music-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Band")).unwrap();
        let mut utf16 = vec![1u8, 0xFF, 0xFE];
        utf16.extend("恋、はじめました".encode_utf16().flat_map(u16::to_le_bytes));
        let picture = frame("APIC", &vec![0x55; 300_000]);
        std::fs::write(dir.join("a.mp3"), tagged(&[frame("TPE1", b"\0=LOVE"), picture, frame("TIT2", &utf16)])).unwrap();
        let mut v1 = vec![0u8; 500];
        v1.extend_from_slice(b"TAG");
        v1.extend_from_slice(&[b"Old Song".as_slice(), &[0; 22], b"Old Band", &[0; 22], &[0; 65]].concat());
        std::fs::write(dir.join("Band/02 Other.MP3"), v1).unwrap();
        std::fs::write(dir.join("Band/03 Plain.mp3"), b"").unwrap();
        std::fs::write(dir.join("Band/._03 Plain.mp3"), b"").unwrap();
        std::fs::write(dir.join("x.flac"), b"").unwrap();
        let library = scan(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        let got: Vec<(String, String, String)> = library.songs.iter().map(|s| {
            let n = s.tags.clone().unwrap_or(s.file.clone());
            (s.key.clone(), n.artist, n.title)
        }).collect();
        let row = |k: &str, a: &str, t: &str| (k.to_owned(), a.to_owned(), t.to_owned());
        assert_eq!(got, [row("a.mp3", "=LOVE", "恋、はじめました"), row("Band/03 Plain.mp3", "Band", "Plain"), row("Band/02 Other.MP3", "Old Band", "Old Song")]);
        assert_eq!(library.other, ["x.flac"]);
    }

    #[test]
    fn the_known_songs_round_trip() {
        let known = Known(vec![("=love-a b.mp3".into(), true), ("Band/x.mp3".into(), false)]);
        assert_eq!(Known::parse(&known.text()), known);
        assert_eq!((known.on("Band/x.mp3"), known.on("new.mp3")), (Some(false), None));
    }

    #[test]
    fn damaged_files_do_not_stop_the_decoder() {
        let path = std::env::temp_dir().join(format!("vita-music-bad-{}.mp3", std::process::id()));
        for bytes in [vec![], vec![0xFF; 40_000], tagged(&[frame("TIT2", b"\0x")]), (0..50_000u32).map(|i| (i * 7919 >> 5) as u8).collect()] {
            std::fs::write(&path, bytes).unwrap();
            if let Ok(mut mp3) = crate::mp3::Mp3::open(&path) {
                let _ = mp3.level();
            }
        }
        std::fs::remove_file(&path).unwrap();
    }
}
