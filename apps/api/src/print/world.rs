//! What Typst may see while it lays out one print (D-85): the layout, the page
//! frame, the two JSON files with the data and the bundled fonts. There is no
//! other file, no package and no clock.

use typst::{
    Library, LibraryExt, World,
    diag::{FileError, FileResult},
    foundations::{Bytes, Datetime, Duration},
    syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot},
    text::{Font, FontBook},
    utils::LazyHash,
};

/// Compiled into the binary, so a print looks the same on every Installation.
const FONTS: [&[u8]; 4] = [
    include_bytes!("../../assets/fonts/LiberationSans-Regular.ttf"),
    include_bytes!("../../assets/fonts/LiberationSans-Bold.ttf"),
    include_bytes!("../../assets/fonts/LiberationSerif-Regular.ttf"),
    include_bytes!("../../assets/fonts/LiberationSerif-Bold.ttf"),
];

const PAGE: &str = include_str!("layouts/page.typ");

/// What every print shares, read once.
pub(super) struct Shelf {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

impl Shelf {
    pub(super) fn new() -> anyhow::Result<Self> {
        let fonts: Vec<Font> = FONTS
            .into_iter()
            .flat_map(|font| Font::iter(Bytes::new(font)))
            .collect();
        anyhow::ensure!(fonts.len() == FONTS.len(), "a bundled font does not load");
        Ok(Self {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
        })
    }
}

/// The world of one part of a print.
pub(super) struct PrintWorld<'a> {
    shelf: &'a Shelf,
    main: Source,
    page: Source,
    head: Bytes,
    part: Bytes,
}

impl<'a> PrintWorld<'a> {
    pub(super) fn new(
        shelf: &'a Shelf,
        layout: &str,
        head: &serde_json::Value,
        part: &serde_json::Value,
    ) -> anyhow::Result<Self> {
        let json = |value: &serde_json::Value| Bytes::new(value.to_string().into_bytes());
        Ok(Self {
            shelf,
            main: Source::new(file_id("main.typ")?, layout.to_owned()),
            page: Source::new(file_id("page.typ")?, PAGE.to_owned()),
            head: json(head),
            part: json(part),
        })
    }
}

fn file_id(path: &str) -> anyhow::Result<FileId> {
    let path = VirtualPath::new(path)
        .map_err(|error| anyhow::anyhow!("the path {path} is invalid: {error:?}"))?;
    Ok(FileId::new(RootedPath::new(VirtualRoot::Project, path)))
}

impl World for PrintWorld<'_> {
    fn library(&self) -> &LazyHash<Library> {
        &self.shelf.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.shelf.book
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        [&self.main, &self.page]
            .into_iter()
            .find(|source| source.id() == id)
            .cloned()
            .ok_or(FileError::AccessDenied)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        [("head.json", &self.head), ("part.json", &self.part)]
            .into_iter()
            .find(|(path, _)| file_id(path).is_ok_and(|known| known == id))
            .map(|(_, data)| data.clone())
            .ok_or(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.shelf.fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_sees_nothing_but_its_own_files() {
        let shelf = Shelf::new().unwrap();
        let data = serde_json::Value::Null;
        let world = PrintWorld::new(&shelf, "", &data, &data).unwrap();
        for path in ["main.typ", "page.typ"] {
            assert!(world.source(file_id(path).unwrap()).is_ok(), "{path}");
        }
        for path in ["head.json", "part.json"] {
            assert!(world.file(file_id(path).unwrap()).is_ok(), "{path}");
        }
        for path in ["etc/passwd", "Cargo.toml", "other.typ"] {
            let id = file_id(path).unwrap();
            assert!(world.source(id).is_err(), "{path}");
            assert!(world.file(id).is_err(), "{path}");
        }
        let package = FileId::new(RootedPath::new(
            VirtualRoot::Package("@preview/example:0.1.0".parse().unwrap()),
            VirtualPath::new("lib.typ").unwrap(),
        ));
        assert!(world.source(package).is_err());
        assert!(world.file(package).is_err());
        assert!(world.today(None).is_none());
    }
}
