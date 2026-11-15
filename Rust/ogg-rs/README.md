# ogg-rs

The Ogg container in pure Rust: a port of [libogg](https://github.com/xiph/ogg) 1.3.5 by the
Xiph.Org Foundation. It has no dependencies and no `unsafe` code, and it gives the same bytes
as the C library in both directions.

(`ogg-rs` is a working name, while the crate lives in Noolith's repository.)

## What is in it

Everything the C library has:

- **Reading.** `SyncState` takes the bytes of a file, in pieces of any size, and finds the
  pages in them, past damage where there is some. `StreamState` takes the pages of one stream
  and gives its packets, and says where packets are missing.
- **Writing.** `StreamState` takes packets and gives pages, with the C library's choices of
  where a page ends (`pageout`, `pageout_fill`, `flush`, `flush_fill`).
- **The bit packers** a codec reads and writes its packets with: least significant bit first
  (`PackWriter`, `PackReader`, the C library's `oggpack_*`) and most significant bit first
  (`PackWriterB`, `PackReaderB`, its `oggpackB_*`).

The functions keep the C library's names without the `ogg_` prefix, as methods, and return
what it returns, so its documentation reads for this crate too.

```rust
use ogg_rs::{StreamState, SyncState};

fn packets(file: &[u8]) -> Vec<Vec<u8>> {
    let mut sync = SyncState::new();
    sync.write(file);
    let mut stream: Option<StreamState> = None;
    let mut found = Vec::new();
    loop {
        let (got, page) = sync.pageout();
        if got == 0 {
            break; // no more whole pages
        }
        let Some(page) = page else { continue }; // bytes skipped to the next page
        let stream = stream.get_or_insert_with(|| StreamState::new(page.serialno()));
        if stream.pagein(&page) != 0 {
            continue; // a page of another stream
        }
        while let (1, Some(packet)) = stream.packetout() {
            found.push(packet.packet.to_vec());
        }
    }
    found
}
```

## Where it differs from the C library

- A page or a packet the C library returns as pointers into its own buffers is a pair of
  slices borrowed from the state here: it is good until the next call on that state, and the
  compiler holds you to it.
- There is nothing to free: `ogg_stream_destroy`, `ogg_sync_destroy` and `ogg_packet_clear`
  have no counterpart. `clear` is still there, and leaves a state that refuses every call, as
  in the C library.
- A page number is never negative (the C library's `long` where it has 64 bits).
- `StreamState::pagein` refuses a page put together by hand whose lengths disagree with its
  segment table, where the C library would read past its end.

## How it is checked

`compare/compare.sh <folder with libogg's sources>` builds `compare/dump.c` against the C
library and runs it beside `examples/dump.rs` on made-up input: the bit packers written and
read back in both orders, with writes and reads that fail; and packets of every awkward size
turned into pages of several streams, the bytes then damaged (flipped, cut out, garbage put
in) and read back in pieces. Both print every page, packet and return value, and the two
printouts have to be the same byte for byte.

`cargo test` runs the first forty seeds of that against what the C library printed for them,
so the check is there without the C library too.

## Licence

The same as libogg's, the BSD 3-clause licence of the Xiph.Org Foundation: see `LICENSE`.
