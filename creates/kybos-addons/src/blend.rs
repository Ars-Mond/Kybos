//! Reader for the struct data of uncompressed `.blend` files.
//!
//! A `.blend` file is a header followed by blocks. A block header names the block with a four-character code, gives the address its data had in memory when the file was written and the index of its struct in the SDNA catalogue, which the `DNA1` block holds. The catalogue lists every struct with its members, so [`StructRef`] reads members by name and the reader works across Blender versions whose structs differ.
//!
//! Pointers in the data are addresses from the writing session; [`BlendFile`] resolves them through the address in each block header.

use std::collections::{HashMap, HashSet};

use crate::error::BlendError;

/// Magic bytes at the start of an uncompressed `.blend` file.
const MAGIC: &[u8] = b"BLENDER";
/// Magic bytes of gzip, which Blender used for compressed files before 3.0.
const GZIP_MAGIC: &[u8] = &[0x1f, 0x8b];
/// Magic bytes of Zstandard, which Blender uses for compressed files since 3.0.
const ZSTD_MAGIC: &[u8] = &[0x28, 0xb5, 0x2f, 0xfd];
/// Length of the original header: magic, pointer size, byte order and a three-digit version.
const HEADER_V0_LEN: usize = 12;
/// Length of the format version 1 header: magic, header length, pointer size, format version, byte order and a four-digit version.
const HEADER_V1_LEN: usize = 17;
/// Code of the block that ends the file.
const END_CODE: [u8; 4] = *b"ENDB";
/// Code of the block that holds the SDNA catalogue.
const DNA_CODE: [u8; 4] = *b"DNA1";
/// Error for a struct catalogue that cannot be decoded.
const BAD_SDNA: BlendError = BlendError::Malformed("damaged struct catalogue");

/// Byte order of the integers in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Endian {
    Little,
    Big,
}

/// A byte slice read with the byte order of its file; every read past the end yields `None`.
#[derive(Clone, Copy)]
struct Bytes<'a> {
    data: &'a [u8],
    endian: Endian,
}

macro_rules! integer_readers {
    ($($name:ident: $ty:ty),* $(,)?) => {
        $(
            fn $name(self, offset: usize) -> Option<$ty> {
                let bytes = self.array(offset)?;
                Some(match self.endian {
                    Endian::Little => <$ty>::from_le_bytes(bytes),
                    Endian::Big => <$ty>::from_be_bytes(bytes),
                })
            }
        )*
    };
}

impl Bytes<'_> {
    fn array<const N: usize>(self, offset: usize) -> Option<[u8; N]> {
        self.data
            .get(offset..offset.checked_add(N)?)?
            .try_into()
            .ok()
    }

    integer_readers!(u16: u16, u32: u32, u64: u64, i32: i32, i64: i64);
}

/// Layout of the block headers of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockHeader {
    /// `code, len: i32, old: u32, sdna: i32, nr: i32`, written by 32-bit builds.
    Small4,
    /// `code, len: i32, old: u64, sdna: i32, nr: i32`, written by 64-bit builds with the original file header.
    Small8,
    /// `code, sdna: i32, old: u64, len: i64, nr: i64`, used with the format version 1 file header.
    Large8,
}

impl BlockHeader {
    const fn size(self) -> usize {
        match self {
            Self::Small4 => 20,
            Self::Small8 => 24,
            Self::Large8 => 32,
        }
    }
}

/// What the file header says about the rest of the file.
#[derive(Debug)]
struct Header {
    len: usize,
    endian: Endian,
    pointer_size: usize,
    blocks: BlockHeader,
    version: u32,
}

fn parse_header(data: &[u8]) -> Result<Header, BlendError> {
    if data.starts_with(GZIP_MAGIC) || data.starts_with(ZSTD_MAGIC) {
        return Err(BlendError::Compressed);
    }
    if !data.starts_with(MAGIC) {
        return Err(BlendError::NotBlend);
    }
    // The original header has a pointer-size character after the magic; format version 1 has a two-digit header length there.
    match data.get(MAGIC.len()) {
        Some(byte) if byte.is_ascii_digit() => parse_header_v1(data),
        _ => parse_header_v0(data),
    }
}

fn parse_header_v0(data: &[u8]) -> Result<Header, BlendError> {
    let Some(&[.., pointer, endian, d1, d2, d3]) = data.get(..HEADER_V0_LEN) else {
        return Err(BlendError::Malformed("truncated file header"));
    };
    let (pointer_size, blocks) = match pointer {
        b'_' => (4, BlockHeader::Small4),
        b'-' => (8, BlockHeader::Small8),
        _ => return Err(BlendError::Unsupported),
    };
    Ok(Header {
        len: HEADER_V0_LEN,
        endian: parse_endian(endian)?,
        pointer_size,
        blocks,
        version: parse_digits(&[d1, d2, d3])?,
    })
}

fn parse_header_v1(data: &[u8]) -> Result<Header, BlendError> {
    let Some(&[.., l1, l2, pointer, f1, f2, endian, d1, d2, d3, d4]) = data.get(..HEADER_V1_LEN)
    else {
        return Err(BlendError::Malformed("truncated file header"));
    };
    if [l1, l2] != *b"17" || pointer != b'-' || [f1, f2] != *b"01" {
        return Err(BlendError::Unsupported);
    }
    Ok(Header {
        len: HEADER_V1_LEN,
        endian: parse_endian(endian)?,
        pointer_size: 8,
        blocks: BlockHeader::Large8,
        version: parse_digits(&[d1, d2, d3, d4])?,
    })
}

fn parse_endian(byte: u8) -> Result<Endian, BlendError> {
    match byte {
        b'v' => Ok(Endian::Little),
        b'V' => Ok(Endian::Big),
        _ => Err(BlendError::Unsupported),
    }
}

fn parse_digits(digits: &[u8]) -> Result<u32, BlendError> {
    digits.iter().try_fold(0u32, |value, &digit| {
        if digit.is_ascii_digit() {
            Ok(value * 10 + u32::from(digit - b'0'))
        } else {
            Err(BlendError::Malformed(
                "the version in the file header is not a number",
            ))
        }
    })
}

/// A block header with the position of the block's data in the file.
#[derive(Debug)]
struct Block {
    code: [u8; 4],
    sdna: usize,
    old: u64,
    start: usize,
    end: usize,
}

fn parse_blocks(data: &[u8], header: &Header) -> Result<Vec<Block>, BlendError> {
    let mut blocks = Vec::new();
    let mut offset = header.len;
    let size = header.blocks.size();
    // A file that ends without `ENDB` keeps the blocks read so far.
    while let Some(head_end) = offset.checked_add(size)
        && let Some(head) = data.get(offset..head_end)
    {
        let bytes = Bytes {
            data: head,
            endian: header.endian,
        };
        let code = bytes.array::<4>(0);
        if code == Some(END_CODE) {
            break;
        }
        let fields = match header.blocks {
            BlockHeader::Small4 => (
                bytes.i32(4).map(i64::from),
                bytes.u32(8).map(u64::from),
                bytes.i32(12),
            ),
            BlockHeader::Small8 => (bytes.i32(4).map(i64::from), bytes.u64(8), bytes.i32(16)),
            BlockHeader::Large8 => (bytes.i64(16), bytes.u64(8), bytes.i32(4)),
        };
        let (Some(code), (Some(len), Some(old), Some(sdna))) = (code, fields) else {
            return Err(BlendError::Malformed("truncated block header"));
        };
        let len =
            usize::try_from(len).map_err(|_| BlendError::Malformed("negative block length"))?;
        let sdna =
            usize::try_from(sdna).map_err(|_| BlendError::Malformed("negative struct index"))?;
        let end = head_end
            .checked_add(len)
            .filter(|&end| end <= data.len())
            .ok_or(BlendError::Malformed(
                "a block runs past the end of the file",
            ))?;
        blocks.push(Block {
            code,
            sdna,
            old,
            start: head_end,
            end,
        });
        offset = end;
    }
    Ok(blocks)
}

/// The struct catalogue of a file.
#[derive(Debug)]
struct Sdna {
    structs: Vec<StructDef>,
}

/// A struct of the catalogue with its members laid out.
#[derive(Debug)]
struct StructDef {
    name: String,
    members: Vec<Member>,
}

impl StructDef {
    fn member(&self, name: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.name == name)
    }
}

/// A struct member with its place in the struct's data.
#[derive(Debug)]
struct Member {
    /// Name without pointer stars, parentheses and array sizes, e.g. `module` for `module[128]`.
    name: String,
    pointer: bool,
    offset: usize,
    size: usize,
}

/// Sequential reader over the bytes of the struct catalogue.
struct Cursor<'a> {
    bytes: Bytes<'a>,
    offset: usize,
}

impl Cursor<'_> {
    fn tag(&mut self, tag: &[u8; 4]) -> Result<(), BlendError> {
        if self.bytes.array::<4>(self.offset) != Some(*tag) {
            return Err(BAD_SDNA);
        }
        self.offset += 4;
        Ok(())
    }

    fn u16(&mut self) -> Result<u16, BlendError> {
        let value = self.bytes.u16(self.offset).ok_or(BAD_SDNA)?;
        self.offset += 2;
        Ok(value)
    }

    fn count(&mut self) -> Result<usize, BlendError> {
        let value = self.bytes.u32(self.offset).ok_or(BAD_SDNA)?;
        self.offset += 4;
        usize::try_from(value).map_err(|_| BAD_SDNA)
    }

    /// Reads a count followed by that many NUL-terminated strings.
    fn strings(&mut self) -> Result<Vec<String>, BlendError> {
        let count = self.count()?;
        let mut strings = Vec::with_capacity(count.min(self.bytes.data.len()));
        for _ in 0..count {
            let rest = self.bytes.data.get(self.offset..).ok_or(BAD_SDNA)?;
            let end = rest.iter().position(|&b| b == 0).ok_or(BAD_SDNA)?;
            let text = rest.get(..end).ok_or(BAD_SDNA)?;
            strings.push(String::from_utf8_lossy(text).into_owned());
            self.offset += end + 1;
        }
        Ok(strings)
    }

    /// Skips the padding that keeps each section on a four-byte boundary of the catalogue.
    fn align(&mut self) {
        self.offset = self.offset.next_multiple_of(4);
    }
}

impl Sdna {
    /// Decodes the `DNA1` block: member names, type names, type sizes and structs.
    fn parse(bytes: Bytes<'_>, pointer_size: usize) -> Result<Self, BlendError> {
        let mut cursor = Cursor { bytes, offset: 0 };
        cursor.tag(b"SDNA")?;
        cursor.tag(b"NAME")?;
        let names = cursor.strings()?;
        cursor.align();
        cursor.tag(b"TYPE")?;
        let types = cursor.strings()?;
        cursor.align();
        cursor.tag(b"TLEN")?;
        let sizes = (0..types.len())
            .map(|_| cursor.u16())
            .collect::<Result<Vec<_>, _>>()?;
        cursor.align();
        cursor.tag(b"STRC")?;
        let count = cursor.count()?;
        let mut structs = Vec::with_capacity(count.min(bytes.data.len()));
        for _ in 0..count {
            let type_index = usize::from(cursor.u16()?);
            let member_count = cursor.u16()?;
            let mut members = Vec::with_capacity(usize::from(member_count));
            let mut offset = 0usize;
            for _ in 0..member_count {
                let member_type = usize::from(cursor.u16()?);
                let raw = names.get(usize::from(cursor.u16()?)).ok_or(BAD_SDNA)?;
                let type_size = usize::from(*sizes.get(member_type).ok_or(BAD_SDNA)?);
                let pointer = is_pointer(raw);
                // Structs carry explicit padding members, so each member starts where the previous one ends.
                let size = if pointer { pointer_size } else { type_size }
                    .checked_mul(array_len(raw))
                    .ok_or(BAD_SDNA)?;
                members.push(Member {
                    name: bare_name(raw).to_owned(),
                    pointer,
                    offset,
                    size,
                });
                offset = offset.checked_add(size).ok_or(BAD_SDNA)?;
            }
            let name = types.get(type_index).ok_or(BAD_SDNA)?.clone();
            structs.push(StructDef { name, members });
        }
        Ok(Self { structs })
    }
}

/// Returns `true` for pointer members such as `*next`, `**mat` or `(*func)()`, using Blender's own rule.
fn is_pointer(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.first() == Some(&b'*') || bytes.get(1) == Some(&b'*')
}

/// Number of elements of an array member: the product of its `[N]` sizes, or 1.
fn array_len(raw: &str) -> usize {
    raw.split('[')
        .skip(1)
        .filter_map(|part| part.split(']').next()?.trim().parse::<usize>().ok())
        .fold(1, usize::saturating_mul)
}

/// Member name without pointer stars, parentheses and array sizes.
fn bare_name(raw: &str) -> &str {
    raw.trim_start_matches(['*', '('])
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .next()
        .unwrap_or_default()
}

/// A parsed `.blend` file kept in memory.
pub(crate) struct BlendFile {
    data: Vec<u8>,
    endian: Endian,
    pointer_size: usize,
    version: u32,
    blocks: Vec<Block>,
    sdna: Sdna,
    /// Index into `blocks` by the address the block's data had when the file was written.
    by_address: HashMap<u64, usize>,
}

impl BlendFile {
    /// Parses the header, the block headers and the struct catalogue of `data`.
    ///
    /// # Errors
    ///
    /// Returns [`BlendError::Compressed`] for gzip or Zstandard files, [`BlendError::NotBlend`] without the `.blend` magic, [`BlendError::Unsupported`] for an unknown header format and [`BlendError::Malformed`] for truncated or inconsistent data.
    pub(crate) fn parse(data: Vec<u8>) -> Result<Self, BlendError> {
        let header = parse_header(&data)?;
        let blocks = parse_blocks(&data, &header)?;
        let dna = blocks
            .iter()
            .find(|b| b.code == DNA_CODE)
            .ok_or(BlendError::Malformed("no struct catalogue"))?;
        let dna_bytes = Bytes {
            data: data.get(dna.start..dna.end).ok_or(BAD_SDNA)?,
            endian: header.endian,
        };
        let sdna = Sdna::parse(dna_bytes, header.pointer_size)?;
        let mut by_address = HashMap::with_capacity(blocks.len());
        for (index, block) in blocks.iter().enumerate() {
            if block.old != 0 {
                by_address.entry(block.old).or_insert(index);
            }
        }
        Ok(Self {
            data,
            endian: header.endian,
            pointer_size: header.pointer_size,
            version: header.version,
            blocks,
            sdna,
            by_address,
        })
    }

    /// Blender version that wrote the file, e.g. `402` for 4.2.
    pub(crate) fn version(&self) -> u32 {
        self.version
    }

    /// The struct in the first block with `code`, e.g. `USER` for the preferences.
    pub(crate) fn first_struct(&self, code: [u8; 4]) -> Option<StructRef<'_>> {
        self.blocks
            .iter()
            .find(|b| b.code == code)
            .and_then(|b| self.struct_of(b))
    }

    fn struct_of(&self, block: &Block) -> Option<StructRef<'_>> {
        Some(StructRef {
            file: self,
            def: self.sdna.structs.get(block.sdna)?,
            data: self.data.get(block.start..block.end)?,
        })
    }

    fn at_address(&self, address: u64) -> Option<StructRef<'_>> {
        let index = *self.by_address.get(&address)?;
        self.struct_of(self.blocks.get(index)?)
    }

    fn pointer_at(&self, data: &[u8], offset: usize) -> Option<u64> {
        let bytes = Bytes {
            data,
            endian: self.endian,
        };
        match self.pointer_size {
            4 => bytes.u32(offset).map(u64::from),
            _ => bytes.u64(offset),
        }
    }

    /// Structs of a linked list starting at `first`, following each element's `next` pointer.
    fn chain(&self, first: u64) -> Vec<StructRef<'_>> {
        let mut items = Vec::new();
        let mut seen = HashSet::new();
        let mut next = first;
        // The address set stops a damaged list that loops back on itself.
        while next != 0 && seen.insert(next) {
            let Some(item) = self.at_address(next) else {
                break;
            };
            next = item.pointer("next").unwrap_or(0);
            items.push(item);
        }
        items
    }
}

/// One struct in a block, read by member name.
#[derive(Clone, Copy)]
pub(crate) struct StructRef<'f> {
    file: &'f BlendFile,
    def: &'f StructDef,
    data: &'f [u8],
}

impl<'f> StructRef<'f> {
    /// Name of the struct type, e.g. `UserDef`.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "used by tests to check block types")
    )]
    pub(crate) fn type_name(&self) -> &'f str {
        &self.def.name
    }

    /// Returns `true` if the struct has a member called `member`.
    pub(crate) fn has(&self, member: &str) -> bool {
        self.def.member(member).is_some()
    }

    fn field(&self, member: &str) -> Option<(&'f Member, &'f [u8])> {
        let member = self.def.member(member)?;
        let end = member.offset.checked_add(member.size)?;
        Some((member, self.data.get(member.offset..end)?))
    }

    /// Text of a `char` array member up to the first NUL byte, with invalid UTF-8 replaced.
    pub(crate) fn string(&self, member: &str) -> Option<String> {
        let (member, bytes) = self.field(member)?;
        if member.pointer {
            return None;
        }
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        Some(String::from_utf8_lossy(bytes.get(..end)?).into_owned())
    }

    /// Value of an integer member of 1, 2, 4 or 8 bytes, read as unsigned.
    pub(crate) fn uint(&self, member: &str) -> Option<u64> {
        let (member, bytes) = self.field(member)?;
        if member.pointer {
            return None;
        }
        let reader = Bytes {
            data: bytes,
            endian: self.file.endian,
        };
        match bytes.len() {
            1 => bytes.first().copied().map(u64::from),
            2 => reader.u16(0).map(u64::from),
            4 => reader.u32(0).map(u64::from),
            8 => reader.u64(0),
            _ => None,
        }
    }

    /// Address stored in a pointer member.
    pub(crate) fn pointer(&self, member: &str) -> Option<u64> {
        let (member, bytes) = self.field(member)?;
        if !member.pointer {
            return None;
        }
        self.file.pointer_at(bytes, 0)
    }

    /// Elements of a `ListBase` member, a pair of `first` and `last` pointers, in list order.
    pub(crate) fn list(&self, member: &str) -> Vec<StructRef<'f>> {
        let first = self.field(member).and_then(|(member, bytes)| {
            let is_list = !member.pointer && member.size == 2 * self.file.pointer_size;
            is_list.then(|| self.file.pointer_at(bytes, 0)).flatten()
        });
        first
            .map(|first| self.file.chain(first))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{BlendLayout, BlendWriter};

    /// Writes a file with a `UserDef` holding a version, a path and a list of two add-ons.
    fn sample(layout: BlendLayout) -> Vec<u8> {
        let mut w = BlendWriter::new(layout);
        w.define("ListBase", &[("void", "*first"), ("void", "*last")]);
        let addon = w.define(
            "bAddon",
            &[
                ("bAddon", "*next"),
                ("bAddon", "*prev"),
                ("char", "module[32]"),
                ("IDProperty", "*prop"),
            ],
        );
        let user = w.define(
            "UserDef",
            &[
                ("int", "versionfile"),
                ("short", "flag"),
                ("short", "_pad[1]"),
                ("char", "pythondir[12]"),
                ("ListBase", "addons"),
                ("uint8_t", "small"),
                ("char", "_pad1[7]"),
            ],
        );
        let mut first = w.instance(addon);
        first.set_str("module", "node_wrangler");
        first.set_ptr("next", 0x2000);
        let mut second = w.instance(addon);
        second.set_str("module", "bl_ext.user_default.tool");
        second.set_ptr("prev", 0x1000);
        let mut prefs = w.instance(user);
        prefs.set_uint("versionfile", 402);
        prefs.set_uint("flag", 0x1234);
        prefs.set_str("pythondir", "C:/py");
        prefs.set_list("addons", 0x1000, 0x2000);
        prefs.set_uint("small", 7);
        w.block(*b"USER", user, 0x500, prefs.into_bytes());
        w.block(*b"DATA", addon, 0x1000, first.into_bytes());
        w.block(*b"DATA", addon, 0x2000, second.into_bytes());
        w.finish()
    }

    fn check_sample(layout: BlendLayout) {
        let file = BlendFile::parse(sample(layout)).unwrap();
        assert_eq!(file.version(), layout.version);
        let user = file.first_struct(*b"USER").unwrap();
        assert_eq!(user.type_name(), "UserDef");
        assert!(user.has("addons"));
        assert!(!user.has("extension_repos"));
        assert_eq!(user.uint("versionfile"), Some(402));
        assert_eq!(user.uint("flag"), Some(0x1234));
        assert_eq!(user.uint("small"), Some(7));
        assert_eq!(user.string("pythondir").as_deref(), Some("C:/py"));
        let modules: Vec<String> = user
            .list("addons")
            .iter()
            .filter_map(|a| a.string("module"))
            .collect();
        assert_eq!(modules, ["node_wrangler", "bl_ext.user_default.tool"]);
    }

    #[test]
    fn reads_little_endian_files_with_eight_byte_pointers() {
        check_sample(BlendLayout::V0_LE64);
    }

    #[test]
    fn reads_big_endian_files_with_four_byte_pointers() {
        check_sample(BlendLayout::V0_BE32);
    }

    #[test]
    fn reads_files_with_the_version_1_header() {
        check_sample(BlendLayout::V1_LE64);
    }

    #[test]
    fn member_offsets_follow_the_catalogue() {
        let file = BlendFile::parse(sample(BlendLayout::V0_LE64)).unwrap();
        let user = file.first_struct(*b"USER").unwrap();
        let offsets: Vec<(&str, usize, usize)> = user
            .def
            .members
            .iter()
            .map(|m| (m.name.as_str(), m.offset, m.size))
            .collect();
        assert_eq!(
            offsets,
            [
                ("versionfile", 0, 4),
                ("flag", 4, 2),
                ("_pad", 6, 2),
                ("pythondir", 8, 12),
                ("addons", 20, 16),
                ("small", 36, 1),
                ("_pad1", 37, 7),
            ]
        );
    }

    #[test]
    fn member_names_lose_pointers_and_sizes() {
        assert_eq!(bare_name("*next"), "next");
        assert_eq!(bare_name("**mat"), "mat");
        assert_eq!(bare_name("(*func)()"), "func");
        assert_eq!(bare_name("module[128]"), "module");
        assert_eq!(bare_name("matrix[4][4]"), "matrix");
        assert!(is_pointer("*next"));
        assert!(is_pointer("(*func)()"));
        assert!(!is_pointer("module[128]"));
        assert_eq!(array_len("matrix[4][4]"), 16);
        assert_eq!(array_len("name"), 1);
    }

    #[test]
    fn a_list_that_loops_back_ends() {
        let mut w = BlendWriter::new(BlendLayout::V0_LE64);
        w.define("ListBase", &[("void", "*first"), ("void", "*last")]);
        let item = w.define("Item", &[("Item", "*next"), ("int", "value")]);
        let owner = w.define("UserDef", &[("ListBase", "items")]);
        let mut a = w.instance(item);
        a.set_ptr("next", 0x20);
        a.set_uint("value", 1);
        let mut b = w.instance(item);
        b.set_ptr("next", 0x10);
        b.set_uint("value", 2);
        let mut user = w.instance(owner);
        user.set_list("items", 0x10, 0x20);
        w.block(*b"USER", owner, 0x5, user.into_bytes());
        w.block(*b"DATA", item, 0x10, a.into_bytes());
        w.block(*b"DATA", item, 0x20, b.into_bytes());
        let file = BlendFile::parse(w.finish()).unwrap();
        let values: Vec<u64> = file
            .first_struct(*b"USER")
            .unwrap()
            .list("items")
            .iter()
            .filter_map(|i| i.uint("value"))
            .collect();
        assert_eq!(values, [1, 2]);
    }

    #[test]
    fn rejects_files_that_are_not_plain_blend_files() {
        assert!(matches!(
            BlendFile::parse(vec![0x1f, 0x8b, 8, 0]),
            Err(BlendError::Compressed)
        ));
        assert!(matches!(
            BlendFile::parse(vec![0x28, 0xb5, 0x2f, 0xfd, 0]),
            Err(BlendError::Compressed)
        ));
        assert!(matches!(
            BlendFile::parse(b"PK\x03\x04".to_vec()),
            Err(BlendError::NotBlend)
        ));
        assert!(matches!(
            BlendFile::parse(b"BLENDER-v4".to_vec()),
            Err(BlendError::Malformed(_))
        ));
        assert!(matches!(
            BlendFile::parse(b"BLENDER17-02v0500".to_vec()),
            Err(BlendError::Unsupported)
        ));
    }

    #[test]
    fn rejects_a_block_longer_than_the_file() {
        let mut data = sample(BlendLayout::V0_LE64);
        // The length field of the first block header follows its four-byte code.
        data[HEADER_V0_LEN + 4..HEADER_V0_LEN + 8].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(matches!(
            BlendFile::parse(data),
            Err(BlendError::Malformed(_))
        ));
    }

    #[test]
    fn a_file_without_a_catalogue_is_damaged() {
        let mut data = sample(BlendLayout::V0_LE64);
        let dna = data.windows(4).position(|w| w == b"DNA1").unwrap();
        data[dna..dna + 4].copy_from_slice(b"XXXX");
        assert!(matches!(
            BlendFile::parse(data),
            Err(BlendError::Malformed("no struct catalogue"))
        ));
    }
}
