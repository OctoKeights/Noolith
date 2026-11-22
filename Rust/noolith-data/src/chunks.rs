//! Reads X-Ray's chunked binary data: a sequence of `{u32 id (bit 31 =
//! compressed), u32 size, data}`. The port of
//! `Converter/NoolithData/include/NoolithData/Chunks.h`, used by OGF models,
//! level files and many other X-Ray formats.

use crate::text::from_game_bytes;
use std::collections::HashMap;
use std::fmt;

/// A value stored little-endian in a game file.
pub trait LittleEndian: Sized {
    const SIZE: usize;
    /// Reads it from exactly `SIZE` bytes.
    fn read_le(bytes: &[u8]) -> Self;
}

macro_rules! little_endian {
    ($($kind:ty),*) => {$(
        impl LittleEndian for $kind {
            const SIZE: usize = std::mem::size_of::<$kind>();
            fn read_le(bytes: &[u8]) -> Self {
                let mut raw = [0u8; std::mem::size_of::<$kind>()];
                raw.copy_from_slice(bytes);
                <$kind>::from_le_bytes(raw)
            }
        }
    )*};
}
little_endian!(u8, i8, u16, i16, u32, i32, u64, i64, f32, f64);

impl<T: LittleEndian, const N: usize> LittleEndian for [T; N] {
    const SIZE: usize = T::SIZE * N;
    fn read_le(bytes: &[u8]) -> Self {
        std::array::from_fn(|i| T::read_le(&bytes[i * T::SIZE..(i + 1) * T::SIZE]))
    }
}

/// Why a read of a game file's binary data failed. The messages are the C++
/// reader's, as the parity check compares them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// A read went past the end of the data.
    UnexpectedEnd,
    /// A seek went past the end of the data.
    SeekPastEnd,
    /// A count read from the file is more than the rest of the data can hold.
    CountTooLarge,
    /// A chunk the format can't do without isn't there. It holds what the
    /// chunk is.
    MissingChunk(String),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::UnexpectedEnd => f.write_str("unexpected end of data"),
            ReadError::SeekPastEnd => f.write_str("seek past end of data"),
            ReadError::CountTooLarge => f.write_str("count larger than the data"),
            ReadError::MissingChunk(what) => write!(f, "missing chunk: {what}"),
        }
    }
}

impl std::error::Error for ReadError {}

/// For the readers that still report their errors as text.
impl From<ReadError> for String {
    fn from(error: ReadError) -> String {
        error.to_string()
    }
}

/// The bit of a chunk's id that says it is compressed.
const COMPRESSED: u32 = 0x8000_0000;

/// A bounds-checked little-endian reader over a byte range. It doesn't own the
/// data.
#[derive(Clone, Copy, Debug, Default)]
pub struct ByteReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    pub fn new(data: &'a [u8]) -> ByteReader<'a> {
        ByteReader { data, pos: 0 }
    }

    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    pub fn size(&self) -> usize {
        self.data.len()
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    pub fn at_end(&self) -> bool {
        self.pos >= self.data.len()
    }

    /// Returns the data from the position on.
    pub fn rest(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }

    pub fn seek(&mut self, pos: usize) -> Result<(), ReadError> {
        if pos > self.data.len() {
            return Err(ReadError::SeekPastEnd);
        }
        self.pos = pos;
        Ok(())
    }

    pub fn skip(&mut self, count: usize) -> Result<(), ReadError> {
        self.seek(self.pos.saturating_add(count))
    }

    /// Reads the next `count` bytes.
    pub fn read(&mut self, count: usize) -> Result<&'a [u8], ReadError> {
        let bytes = self.rest().get(..count).ok_or(ReadError::UnexpectedEnd)?;
        self.pos += count;
        Ok(bytes)
    }

    pub fn get<T: LittleEndian>(&mut self) -> Result<T, ReadError> {
        Ok(T::read_le(self.read(T::SIZE)?))
    }

    pub fn u8(&mut self) -> Result<u8, ReadError> {
        self.get()
    }

    pub fn u16(&mut self) -> Result<u16, ReadError> {
        self.get()
    }

    pub fn u32(&mut self) -> Result<u32, ReadError> {
        self.get()
    }

    pub fn i16(&mut self) -> Result<i16, ReadError> {
        self.get()
    }

    pub fn f32(&mut self) -> Result<f32, ReadError> {
        self.get()
    }

    /// Reads a zero-terminated string (X-Ray's "stringZ"), as a game string.
    pub fn string_z(&mut self) -> String {
        let rest = self.rest();
        let length = rest.iter().position(|&c| c == 0).unwrap_or(rest.len());
        self.pos = self.data.len().min(self.pos + length + 1);
        from_game_bytes(&rest[..length])
    }

    /// Reads a line-terminated string (X-Ray's "r_string"): at least one
    /// character, ended by CR or LF, which are skipped.
    pub fn line_string(&mut self) -> String {
        let is_end_of_line = |c: &u8| matches!(c, b'\r' | b'\n');
        let rest = self.rest();
        // The first character is the string's whatever it is.
        let length = rest
            .iter()
            .skip(1)
            .position(is_end_of_line)
            .map_or(rest.len(), |at| at + 1);
        let text = from_game_bytes(&rest[..length]);
        let ends = rest[length..]
            .iter()
            .take_while(|c| is_end_of_line(c))
            .count();
        self.pos += length + ends;
        text
    }

    /// Returns an error unless `count` items of `item_size` bytes each are left.
    /// Please call it with a count read from the file before allocating for that
    /// many items, so that a broken count fails instead of asking for gigabytes.
    pub fn need_items(&self, count: usize, item_size: usize) -> Result<(), ReadError> {
        if item_size != 0 && count > self.remaining() / item_size {
            return Err(ReadError::CountTooLarge);
        }
        Ok(())
    }

    /// Reads `count` values, checking the size before allocating.
    pub fn array<T: LittleEndian>(&mut self, count: usize) -> Result<Vec<T>, ReadError> {
        self.need_items(count, T::SIZE)?;
        let bytes = self.read(count * T::SIZE)?;
        Ok(bytes.chunks_exact(T::SIZE.max(1)).map(T::read_le).collect())
    }

    /// Returns a sub-reader over the next `count` bytes, and advances past them.
    pub fn sub(&mut self, count: usize) -> Result<ByteReader<'a>, ReadError> {
        Ok(ByteReader::new(self.read(count)?))
    }

    /// Returns the chunks in this reader in file order, from the start, each
    /// with its id as stored (the compressed bit included). It stops at a chunk
    /// that says it is longer than the data.
    pub fn chunks(&self) -> Chunks<'a> {
        Chunks { rest: self.data }
    }

    /// Finds chunk `id` among the chunks in this reader (from the start), and
    /// returns its payload. Compressed chunks are not supported here, as OGF and
    /// level data never compress chunks.
    pub fn chunk(&self, id: u32) -> Option<ByteReader<'a>> {
        self.chunks()
            .find(|&(chunk_id, _)| chunk_id & !COMPRESSED == id)
            .map(|(_, chunk)| chunk)
    }

    /// Returns every chunk in this reader in file order, whatever its id (X-Ray's
    /// `open_chunk_iterator`, for lists whose items are numbered 0, 1, 2, ...).
    pub fn sub_chunks(&self) -> impl Iterator<Item = ByteReader<'a>> + use<'a> {
        self.chunks().map(|(_, chunk)| chunk)
    }

    /// Returns every chunk in this reader in file order with its id, but for those
    /// flagged compressed (which these lists never hold).
    pub fn chunks_with_ids(&self) -> impl Iterator<Item = (u32, ByteReader<'a>)> + use<'a> {
        self.chunks().filter(|&(id, _)| id & COMPRESSED == 0)
    }

    /// Indexes the first chunk of each id (ignoring the compressed bit) in a
    /// single pass, so numbered chunk lists don't rescan from the start.
    pub fn chunk_map(&self) -> HashMap<u32, ByteReader<'a>> {
        let mut by_id = HashMap::new();
        for (chunk_id, chunk) in self.chunks() {
            by_id.entry(chunk_id & !COMPRESSED).or_insert(chunk);
        }
        by_id
    }

    pub fn require_chunk(&self, id: u32, what: &str) -> Result<ByteReader<'a>, ReadError> {
        self.chunk(id)
            .ok_or_else(|| ReadError::MissingChunk(what.to_string()))
    }
}

/// The chunks of a reader, from [`ByteReader::chunks`].
#[derive(Clone, Debug)]
pub struct Chunks<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Chunks<'a> {
    type Item = (u32, ByteReader<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        let mut header = ByteReader::new(self.rest);
        let (id, size) = (header.u32().ok()?, header.u32().ok()? as usize);
        let Some(data) = header.rest().get(..size) else {
            // A chunk longer than the data ends the list.
            self.rest = &[];
            return None;
        };
        self.rest = &header.rest()[size..];
        Some((id, ByteReader::new(data)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_array_reads() {
        // Counts are checked against the data before anything is allocated.
        let bytes = [1u8, 0, 2, 0, 3, 0, 4, 0];
        let mut reader = ByteReader::new(&bytes);
        let four: Vec<u16> = reader.array(4).unwrap();
        assert!(four == [1, 2, 3, 4] && reader.at_end());
        assert!(ByteReader::new(&bytes).array::<u32>(0xFFFF_FFFF).is_err());
        assert_eq!(ByteReader::new(&bytes).get::<[u16; 2]>().unwrap(), [1, 2]);
    }

    #[test]
    fn values_strings_and_chunks() {
        let mut data = Vec::new();
        data.extend_from_slice(&0x8000_0007u32.to_le_bytes()); // chunk 7 (flagged compressed)
        data.extend_from_slice(&3u32.to_le_bytes());
        data.extend_from_slice(b"abc");
        data.extend_from_slice(&9u32.to_le_bytes()); // chunk 9
        data.extend_from_slice(&17u32.to_le_bytes());
        data.extend_from_slice(&1.5f32.to_le_bytes());
        data.extend_from_slice(&(-2i16).to_le_bytes());
        data.extend_from_slice(b"name\0x\r\n\r\ny");
        let reader = ByteReader::new(&data);
        assert_eq!(reader.chunk(7).unwrap().data(), b"abc");
        assert!(
            reader.chunk(8).is_none()
                && reader.require_chunk(8, "eight").err()
                    == Some(ReadError::MissingChunk("eight".to_string()))
        );
        let mut nine = reader.require_chunk(9, "nine").unwrap();
        assert_eq!(
            (nine.f32().unwrap(), nine.i16().unwrap(), nine.string_z()),
            (1.5, -2, "name".to_string())
        );
        assert_eq!(nine.line_string(), "x");
        assert_eq!(nine.line_string(), "y");
        assert!(nine.at_end() && nine.u8().is_err() && nine.string_z().is_empty());
        let mut sub = ByteReader::new(&data);
        assert!(sub.sub(4).unwrap().u32().unwrap() == 0x8000_0007 && sub.position() == 4);
        assert!(
            sub.seek(data.len() + 1).is_err()
                && sub.skip(usize::MAX).is_err()
                && sub.seek(data.len()).is_ok()
        );
        assert_eq!(
            reader
                .sub_chunks()
                .map(|chunk| chunk.size())
                .collect::<Vec<_>>(),
            [3, 17]
        );
        assert_eq!(
            ByteReader::new(&data[..data.len() - 1])
                .sub_chunks()
                .count(),
            1
        );
        assert_eq!(
            reader
                .chunks_with_ids()
                .map(|(id, chunk)| (id, chunk.size()))
                .collect::<Vec<_>>(),
            [(9, 17)]
        );
        // A chunk that says it is longer than the data ends the search.
        assert!(ByteReader::new(&data[..10]).chunk(7).is_none());
    }
}
