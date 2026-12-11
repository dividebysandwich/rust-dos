// The Y, U and V planes (YVU9, each at its own size) of the frames that
// ir32dith.c decodes, as the oxideav-indeo crate decodes them, written to
// OUT as records of a four-byte tag, a 32-bit length and the bytes.
//
//     planes IN.BIN OUT        the films of the probe's input
//     planes OUT.BIN OUT x     the frames the DLL compressed ("cmp ")
use std::io::{Read, Write};
fn u32_at(r: &mut impl Read) -> u32 {
    let mut b = [0; 4];
    r.read_exact(&mut b).unwrap();
    u32::from_le_bytes(b)
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut f = std::io::BufReader::new(std::fs::File::open(&a[1]).unwrap());
    let mut o = std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap());
    let mut rec = |t: &[u8], d: &[u8]| {
        o.write_all(t).unwrap();
        o.write_all(&(d.len() as u32).to_le_bytes()).unwrap();
        o.write_all(d).unwrap();
    };
    if a.len() > 3 {
        // The probe's OUT.BIN: decode its "cmp " records in order.
        let mut d = oxideav_indeo::indeo3::Indeo3PictureDecoder::new();
        let mut all = Vec::new();
        f.read_to_end(&mut all).unwrap();
        let mut off = 0;
        while off + 8 <= all.len() {
            let t = &all[off..off + 4];
            let n = u32::from_le_bytes(all[off + 4..off + 8].try_into().unwrap()) as usize;
            let b = &all[off + 8..off + 8 + n];
            if t == b"cmp " {
                let p = d.decode(b).unwrap();
                rec(b"Y   ", &p.luma);
                rec(b"U   ", &p.chroma_u);
                rec(b"V   ", &p.chroma_v);
            }
            off += 8 + n;
        }
        return;
    }
    let films = u32_at(&mut f);
    for _ in 0..films {
        let n = u32_at(&mut f) as usize;
        let mut h = vec![0; n];
        f.read_exact(&mut h).unwrap();
        let frames = u32_at(&mut f);
        let mut d = oxideav_indeo::indeo3::Indeo3PictureDecoder::new();
        for k in 0..frames {
            let n = u32_at(&mut f) as usize;
            let mut b = vec![0; n];
            f.read_exact(&mut b).unwrap();
            match d.decode(&b) {
                Ok(p) => {
                    rec(b"Y   ", &p.luma);
                    rec(b"U   ", &p.chroma_u);
                    rec(b"V   ", &p.chroma_v);
                }
                Err(e) => {
                    eprintln!("frame {k}: {e:?}");
                    rec(b"ERR ", &[]);
                }
            }
        }
    }
}
