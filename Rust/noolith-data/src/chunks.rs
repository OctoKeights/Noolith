//! Reads X-Ray's chunked binary data: a sequence of `{u32 id (bit 31 =
//! compressed), u32 size, data}`. The port of
//! `Converter/NoolithData/include/NoolithData/Chunks.h`, used by OGF models,
//! level files and many other X-Ray formats.

use crate::text::from_game_bytes;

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

    pub fn seek(&mut self, pos: usize) -> Result<(), String> {
        if pos > self.data.len() {
            return Err("seek past end of data".to_string());
        }
        self.pos = pos;
        Ok(())
    }

    pub fn skip(&mut self, count: usize) -> Result<(), String> {
        self.seek(self.pos.saturating_add(count))
    }

    /// Reads the next `count` bytes.
    pub fn read(&mut self, count: usize) -> Result<&'a [u8], String> {
        if count > self.remaining() {
            return Err("unexpected end of data".to_string());
        }
        let bytes = &self.data[self.pos..self.pos + count];
        self.pos += count;
        Ok(bytes)
    }

    pub fn get<T: LittleEndian>(&mut self) -> Result<T, String> {
        Ok(T::read_le(self.read(T::SIZE)?))
    }

    pub fn u8(&mut self) -> Result<u8, String> {
        self.get()
    }

    pub fn u16(&mut self) -> Result<u16, String> {
        self.get()
    }

    pub fn u32(&mut self) -> Result<u32, String> {
        self.get()
    }

    pub fn s16(&mut self) -> Result<i16, String> {
        self.get()
    }

    pub fn f32(&mut self) -> Result<f32, String> {
        self.get()
    }

    /// Reads a zero-terminated string (X-Ray's "stringZ"), as a game string.
    pub fn string_z(&mut self) -> String {
        let rest = self.rest();
        let length = rest.iter().position(|&c| c == 0).unwrap_or(rest.len());
        self.pos = self.data.len().min(self.pos + length + 1);
        from_game_bytes(&rest[..length])
    }

    /// Reads a line-terminated string (X-Ray's "r_string"): at least one character,
    /// ended by CR/LF, which are skipped.
    pub fn line_string(&mut self) -> String {
        let start = self.pos;
        let end_of_line = |c: u8| c == 13 || c == 10;
        while self.pos < self.data.len() {
            self.pos += 1;
            if self.pos < self.data.len() && end_of_line(self.data[self.pos]) {
                break;
            }
        }
        let text = from_game_bytes(&self.data[start..self.pos]);
        while self.pos < self.data.len() && end_of_line(self.data[self.pos]) {
            self.pos += 1;
        }
        text
    }

    /// Returns an error unless `count` items of `item_size` bytes each are left.
    /// Please call it with a count read from the file before allocating for that
    /// many items, so that a broken count fails instead of asking for gigabytes.
    pub fn need_items(&self, count: usize, item_size: usize) -> Result<(), String> {
        if item_size != 0 && count > self.remaining() / item_size {
            return Err("count larger than the data".to_string());
        }
        Ok(())
    }

    /// Reads `count` values, checking the size before allocating.
    pub fn array<T: LittleEndian>(&mut self, count: usize) -> Result<Vec<T>, String> {
        self.need_items(count, T::SIZE)?;
        let bytes = self.read(count * T::SIZE)?;
        Ok(bytes.chunks_exact(T::SIZE.max(1)).map(T::read_le).collect())
    }

    /// Returns a sub-reader over the next `count` bytes, and advances past them.
    pub fn sub(&mut self, count: usize) -> Result<ByteReader<'a>, String> {
        Ok(ByteReader::new(self.read(count)?))
    }

    /// Finds chunk `id` among the chunks in this reader (from the start), and
    /// returns its payload. Compressed chunks are not supported here, as OGF and
    /// level data never compress chunks.
    pub fn chunk(&self, id: u32) -> Option<ByteReader<'a>> {
        let mut p = 0usize;
        while p + 8 <= self.data.len() {
            let chunk_id = u32::read_le(&self.data[p..p + 4]);
            let size = u32::read_le(&self.data[p + 4..p + 8]) as usize;
            p += 8;
            if size > self.data.len() - p {
                return None;
            }
            if (chunk_id & 0x7FFF_FFFF) == id {
                return Some(ByteReader::new(&self.data[p..p + size]));
            }
            p += size;
        }
        None
    }

    /// Returns every chunk in this reader in file order, whatever its id (X-Ray's
    /// `open_chunk_iterator`, for lists whose items are numbered 0, 1, 2, ...). It
    /// stops at a chunk that says it is longer than the data.
    pub fn sub_chunks(&self) -> Vec<ByteReader<'a>> {
        let mut found = Vec::new();
        let mut p = 0usize;
        while p + 8 <= self.data.len() {
            let size = u32::read_le(&self.data[p + 4..p + 8]) as usize;
            p += 8;
            if size > self.data.len() - p {
                break;
            }
            found.push(ByteReader::new(&self.data[p..p + size]));
            p += size;
        }
        found
    }

    /// Returns every chunk in this reader in file order with its id, but for those
    /// flagged compressed (which these lists never hold). It stops at a chunk that
    /// says it is longer than the data.
    pub fn chunks_with_ids(&self) -> Vec<(u32, ByteReader<'a>)> {
        let mut found = Vec::new();
        let mut p = 0usize;
        while p + 8 <= self.data.len() {
            let id = u32::read_le(&self.data[p..p + 4]);
            let size = u32::read_le(&self.data[p + 4..p + 8]) as usize;
            p += 8;
            if size > self.data.len() - p {
                break;
            }
            if id & 0x8000_0000 == 0 {
                found.push((id, ByteReader::new(&self.data[p..p + size])));
            }
            p += size;
        }
        found
    }

    pub fn require_chunk(&self, id: u32, what: &str) -> Result<ByteReader<'a>, String> {
        self.chunk(id)
            .ok_or_else(|| format!("missing chunk: {what}"))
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
                    == Some("missing chunk: eight".to_string())
        );
        let mut nine = reader.require_chunk(9, "nine").unwrap();
        assert_eq!(
            (nine.f32().unwrap(), nine.s16().unwrap(), nine.string_z()),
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
                .iter()
                .map(|chunk| chunk.size())
                .collect::<Vec<_>>(),
            [3, 17]
        );
        assert_eq!(
            ByteReader::new(&data[..data.len() - 1]).sub_chunks().len(),
            1
        );
        assert_eq!(
            reader
                .chunks_with_ids()
                .iter()
                .map(|(id, chunk)| (*id, chunk.size()))
                .collect::<Vec<_>>(),
            [(9, 17)]
        );
        // A chunk that says it is longer than the data ends the search.
        assert!(ByteReader::new(&data[..10]).chunk(7).is_none());
    }
}
