//! Builders for synthetic `.blend` files and add-on folders used by the tests.

use std::fs;
use std::path::{Path, PathBuf};

/// Header format, pointer size and byte order of a synthetic file.
#[derive(Debug, Clone, Copy)]
pub(crate) struct BlendLayout {
    pub pointer_size: usize,
    pub big_endian: bool,
    pub header_v1: bool,
    pub version: u32,
}

impl BlendLayout {
    /// The original header with 8-byte pointers, as written by 64-bit Blender up to 4.x.
    pub const V0_LE64: Self = Self {
        pointer_size: 8,
        big_endian: false,
        header_v1: false,
        version: 402,
    };
    /// The original header with 4-byte big-endian pointers, as written by old 32-bit PowerPC builds.
    pub const V0_BE32: Self = Self {
        pointer_size: 4,
        big_endian: true,
        header_v1: false,
        version: 279,
    };
    /// The format version 1 header with large block headers.
    pub const V1_LE64: Self = Self {
        pointer_size: 8,
        big_endian: false,
        header_v1: true,
        version: 500,
    };

    fn encode(self, value: u64, size: usize) -> Vec<u8> {
        if self.big_endian {
            value.to_be_bytes()[8 - size..].to_vec()
        } else {
            value.to_le_bytes()[..size].to_vec()
        }
    }
}

/// A member as laid out in a synthetic struct: name, offset and size.
#[derive(Debug, Clone)]
struct Field {
    name: String,
    offset: usize,
    size: usize,
}

#[derive(Debug)]
struct StructSpec {
    type_index: usize,
    members: Vec<(usize, usize)>,
    fields: Vec<Field>,
}

/// Writes a `.blend` file with a hand-made struct catalogue.
pub(crate) struct BlendWriter {
    layout: BlendLayout,
    names: Vec<String>,
    types: Vec<String>,
    sizes: Vec<u16>,
    structs: Vec<StructSpec>,
    blocks: Vec<([u8; 4], usize, u64, Vec<u8>)>,
}

impl BlendWriter {
    pub fn new(layout: BlendLayout) -> Self {
        let mut writer = Self {
            layout,
            names: Vec::new(),
            types: Vec::new(),
            sizes: Vec::new(),
            structs: Vec::new(),
            blocks: Vec::new(),
        };
        for (name, size) in [
            ("char", 1),
            ("uint8_t", 1),
            ("short", 2),
            ("int", 4),
            ("void", 0),
        ] {
            writer.type_index(name, size);
        }
        writer
    }

    fn type_index(&mut self, name: &str, size: u16) -> usize {
        if let Some(index) = self.types.iter().position(|t| t == name) {
            return index;
        }
        self.types.push(name.to_owned());
        self.sizes.push(size);
        self.types.len() - 1
    }

    fn name_index(&mut self, raw: &str) -> usize {
        if let Some(index) = self.names.iter().position(|n| n == raw) {
            return index;
        }
        self.names.push(raw.to_owned());
        self.names.len() - 1
    }

    /// Declares a struct from `(type, member)` pairs and returns its index in the catalogue.
    ///
    /// Structs used by value must be defined before the structs that contain them; pointer targets may be declared later.
    pub fn define(&mut self, name: &str, members: &[(&str, &str)]) -> usize {
        let mut fields = Vec::new();
        let mut specs = Vec::new();
        let mut offset = 0;
        for &(ty, raw) in members {
            let type_index = self.type_index(ty, 0);
            let name_index = self.name_index(raw);
            let pointer = raw.starts_with('*') || raw.starts_with("(*");
            let count: usize = raw
                .split('[')
                .skip(1)
                .map(|part| part.trim_end_matches(']').parse::<usize>().unwrap())
                .product();
            let element = if pointer {
                self.layout.pointer_size
            } else {
                usize::from(self.sizes[type_index])
            };
            let size = element * count;
            let bare = raw
                .trim_start_matches(['*', '('])
                .split(['[', ')'])
                .next()
                .unwrap()
                .to_owned();
            fields.push(Field {
                name: bare,
                offset,
                size,
            });
            specs.push((type_index, name_index));
            offset += size;
        }
        let type_index = self.type_index(name, 0);
        self.sizes[type_index] = u16::try_from(offset).unwrap();
        self.structs.push(StructSpec {
            type_index,
            members: specs,
            fields,
        });
        self.structs.len() - 1
    }

    /// A zeroed instance of a defined struct.
    pub fn instance(&self, struct_index: usize) -> StructData {
        let spec = &self.structs[struct_index];
        let size = spec.fields.iter().map(|f| f.size).sum();
        StructData {
            layout: self.layout,
            fields: spec.fields.clone(),
            bytes: vec![0; size],
        }
    }

    /// Adds a block holding one struct written at address `old`.
    pub fn block(&mut self, code: [u8; 4], struct_index: usize, old: u64, data: Vec<u8>) {
        self.blocks.push((code, struct_index, old, data));
    }

    /// The file: header, the added blocks, the catalogue and the end block.
    pub fn finish(self) -> Vec<u8> {
        let mut out = b"BLENDER".to_vec();
        let endian = if self.layout.big_endian { b'V' } else { b'v' };
        if self.layout.header_v1 {
            out.extend_from_slice(b"17-01");
            out.push(endian);
            out.extend_from_slice(format!("{:04}", self.layout.version).as_bytes());
        } else {
            out.push(if self.layout.pointer_size == 8 {
                b'-'
            } else {
                b'_'
            });
            out.push(endian);
            out.extend_from_slice(format!("{:03}", self.layout.version).as_bytes());
        }
        for (code, sdna, old, data) in &self.blocks {
            self.write_block(&mut out, *code, *sdna, *old, data);
        }
        let dna = self.catalogue();
        self.write_block(&mut out, *b"DNA1", 0, 0, &dna);
        self.write_block(&mut out, *b"ENDB", 0, 0, &[]);
        out
    }

    fn put(&self, out: &mut Vec<u8>, value: u64, size: usize) {
        out.extend_from_slice(&self.layout.encode(value, size));
    }

    fn write_block(&self, out: &mut Vec<u8>, code: [u8; 4], sdna: usize, old: u64, data: &[u8]) {
        let len = u64::try_from(data.len()).unwrap();
        let sdna = u64::try_from(sdna).unwrap();
        out.extend_from_slice(&code);
        if self.layout.header_v1 {
            self.put(out, sdna, 4);
            self.put(out, old, 8);
            self.put(out, len, 8);
            self.put(out, 1, 8);
        } else {
            self.put(out, len, 4);
            self.put(out, old, self.layout.pointer_size);
            self.put(out, sdna, 4);
            self.put(out, 1, 4);
        }
        out.extend_from_slice(data);
    }

    fn catalogue(&self) -> Vec<u8> {
        fn pad(out: &mut Vec<u8>) {
            while !out.len().is_multiple_of(4) {
                out.push(0);
            }
        }
        let count = |n: usize| u64::try_from(n).unwrap();
        let mut out = b"SDNANAME".to_vec();
        self.put(&mut out, count(self.names.len()), 4);
        for name in &self.names {
            out.extend_from_slice(name.as_bytes());
            out.push(0);
        }
        pad(&mut out);
        out.extend_from_slice(b"TYPE");
        self.put(&mut out, count(self.types.len()), 4);
        for name in &self.types {
            out.extend_from_slice(name.as_bytes());
            out.push(0);
        }
        pad(&mut out);
        out.extend_from_slice(b"TLEN");
        for &size in &self.sizes {
            self.put(&mut out, u64::from(size), 2);
        }
        pad(&mut out);
        out.extend_from_slice(b"STRC");
        self.put(&mut out, count(self.structs.len()), 4);
        for spec in &self.structs {
            self.put(&mut out, count(spec.type_index), 2);
            self.put(&mut out, count(spec.members.len()), 2);
            for &(ty, name) in &spec.members {
                self.put(&mut out, count(ty), 2);
                self.put(&mut out, count(name), 2);
            }
        }
        out
    }
}

/// The bytes of one struct, filled member by member.
pub(crate) struct StructData {
    layout: BlendLayout,
    fields: Vec<Field>,
    bytes: Vec<u8>,
}

impl StructData {
    fn field(&self, name: &str) -> (usize, usize) {
        let field = self
            .fields
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no member {name}"));
        (field.offset, field.size)
    }

    fn write(&mut self, offset: usize, value: u64, size: usize) {
        let bytes = self.layout.encode(value, size);
        self.bytes[offset..offset + size].copy_from_slice(&bytes);
    }

    pub fn set_str(&mut self, name: &str, value: &str) {
        let (offset, size) = self.field(name);
        assert!(value.len() < size, "{value} does not fit into {name}");
        self.bytes[offset..offset + value.len()].copy_from_slice(value.as_bytes());
    }

    pub fn set_uint(&mut self, name: &str, value: u64) {
        let (offset, size) = self.field(name);
        self.write(offset, value, size);
    }

    pub fn set_ptr(&mut self, name: &str, address: u64) {
        let (offset, _) = self.field(name);
        self.write(offset, address, self.layout.pointer_size);
    }

    pub fn set_list(&mut self, name: &str, first: u64, last: u64) {
        let (offset, _) = self.field(name);
        let pointer = self.layout.pointer_size;
        self.write(offset, first, pointer);
        self.write(offset + pointer, last, pointer);
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

/// An extension repository to write into a synthetic `userpref.blend`.
pub(crate) struct RepoSpec<'a> {
    pub name: &'a str,
    pub module: &'a str,
    pub custom_dir: &'a str,
    pub flag: u8,
    pub source: u8,
}

/// Settings to write into a synthetic `userpref.blend`.
#[derive(Default)]
pub(crate) struct PrefsSpec<'a> {
    pub enabled: &'a [&'a str],
    /// Script directories; `None` writes the layout before Blender 3.6 with the single `pythondir`.
    pub script_dirs: Option<&'a [&'a str]>,
    pub pythondir: &'a str,
    /// Extension repositories; `None` writes the layout before Blender 4.2.
    pub repos: Option<&'a [RepoSpec<'a>]>,
}

/// Writes a `userpref.blend` with Blender's member names and sizes for the structs Kybos reads.
pub(crate) fn userpref_blend(layout: BlendLayout, spec: &PrefsSpec<'_>) -> Vec<u8> {
    let mut w = BlendWriter::new(layout);
    w.define("ListBase", &[("void", "*first"), ("void", "*last")]);
    let addon = w.define(
        "bAddon",
        &[
            ("bAddon", "*next"),
            ("bAddon", "*prev"),
            ("char", "module[128]"),
            ("IDProperty", "*prop"),
        ],
    );
    let script_dir = w.define(
        "bUserScriptDirectory",
        &[
            ("bUserScriptDirectory", "*next"),
            ("bUserScriptDirectory", "*prev"),
            ("char", "name[64]"),
            ("char", "dir_path[768]"),
        ],
    );
    let repo = w.define(
        "bUserExtensionRepo",
        &[
            ("bUserExtensionRepo", "*next"),
            ("bUserExtensionRepo", "*prev"),
            ("char", "name[64]"),
            ("char", "module[48]"),
            ("char", "*access_token"),
            ("char", "custom_dirpath[1024]"),
            ("char", "remote_url[1024]"),
            ("uint8_t", "flag"),
            ("uint8_t", "source"),
            ("char", "_pad0[6]"),
        ],
    );
    let mut members = vec![
        ("int", "versionfile"),
        ("int", "subversionfile"),
        ("int", "flag"),
        ("char", "pythondir[768]"),
        ("ListBase", "addons"),
    ];
    if spec.script_dirs.is_some() {
        members.push(("ListBase", "script_directories"));
    }
    if spec.repos.is_some() {
        members.push(("ListBase", "extension_repos"));
    }
    let user = w.define("UserDef", &members);

    let mut prefs = w.instance(user);
    prefs.set_uint("versionfile", u64::from(layout.version));
    prefs.set_str("pythondir", spec.pythondir);
    let mut blocks = Vec::new();
    let mut link = |prefs: &mut StructData, member: &str, base: u64, items: Vec<StructData>| {
        let addresses: Vec<u64> = (0..items.len() as u64).map(|i| base + i * 0x10).collect();
        if let (Some(&first), Some(&last)) = (addresses.first(), addresses.last()) {
            prefs.set_list(member, first, last);
        }
        for (index, mut item) in items.into_iter().enumerate() {
            if let Some(&next) = addresses.get(index + 1) {
                item.set_ptr("next", next);
            }
            if index > 0 {
                item.set_ptr("prev", addresses[index - 1]);
            }
            blocks.push((addresses[index], item));
        }
    };
    let addons = spec
        .enabled
        .iter()
        .map(|module| {
            let mut item = w.instance(addon);
            item.set_str("module", module);
            item
        })
        .collect();
    link(&mut prefs, "addons", 0x1000, addons);
    if let Some(dirs) = spec.script_dirs {
        let items = dirs
            .iter()
            .map(|dir| {
                let mut item = w.instance(script_dir);
                item.set_str("name", "Scripts");
                item.set_str("dir_path", dir);
                item
            })
            .collect();
        link(&mut prefs, "script_directories", 0x2000, items);
    }
    if let Some(repos) = spec.repos {
        let items = repos
            .iter()
            .map(|r| {
                let mut item = w.instance(repo);
                item.set_str("name", r.name);
                item.set_str("module", r.module);
                item.set_str("custom_dirpath", r.custom_dir);
                item.set_uint("flag", u64::from(r.flag));
                item.set_uint("source", u64::from(r.source));
                item
            })
            .collect();
        link(&mut prefs, "extension_repos", 0x3000, items);
    }
    w.block(*b"USER", user, 0x100, prefs.into_bytes());
    for (address, item) in blocks {
        // Every list element is a separate DATA block; the parser takes its struct from the block header.
        let struct_index = if address >= 0x3000 {
            repo
        } else if address >= 0x2000 {
            script_dir
        } else {
            addon
        };
        w.block(*b"DATA", struct_index, address, item.into_bytes());
    }
    w.finish()
}

/// An empty scratch folder unique to the test and the process.
pub(crate) fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kybos-addons-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes `content` to `root/relative`, creating the parent folders.
pub(crate) fn put(root: &Path, relative: &str, content: impl AsRef<[u8]>) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}
