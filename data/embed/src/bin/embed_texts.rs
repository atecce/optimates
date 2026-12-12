//! Each line's text as a vector, by all-MiniLM-L6-v2 (sentence-transformers;
//! a BERT of six layers, 384 dimensions) run with candle on the Mac's GPU
//! (Metal) when it has one: the tokens' last hidden states averaged under
//! the attention mask, then scaled to length one. Lines are "ticker \t sic
//! \t text"; the vectors are written one a line, "ticker \t sic \t v1,v2,…",
//! for examples/embeddings to compare with Apple's.
//!
//!     embed-texts MODEL_DIR IN.tsv OUT.tsv [--cpu]
//!
//! MODEL_DIR holds the model's config.json, tokenizer.json and
//! model.safetensors (huggingface.co/sentence-transformers/all-MiniLM-L6-v2).

use std::error::Error;
use std::time::Instant;

use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use candle_transformers::models::bert::{BertModel, Config};
use tokenizers::{PaddingParams, Tokenizer, TruncationParams};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, input, output) = (&args[0], &args[1], &args[2]);
    let device = if args.iter().any(|a| a == "--cpu") { Device::Cpu } else { Device::new_metal(0).unwrap_or(Device::Cpu) };
    let config: Config = serde_json::from_str(&std::fs::read_to_string(format!("{}/config.json", dir))?)?;
    let mut tokenizer = Tokenizer::from_file(format!("{}/tokenizer.json", dir)).map_err(|e| e.to_string())?;
    tokenizer.with_padding(Some(PaddingParams::default()));
    tokenizer.with_truncation(Some(TruncationParams { max_length: 256, ..Default::default() })).map_err(|e| e.to_string())?;
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[format!("{}/model.safetensors", dir)], DType::F32, &device)? };
    let model = BertModel::load(vb, &config)?;

    let rows: Vec<(String, String, String)> = std::fs::read_to_string(input)?.lines().filter_map(|l| {
        let f: Vec<&str> = l.splitn(3, '\t').collect();
        (f.len() == 3).then(|| (f[0].to_string(), f[1].to_string(), f[2].to_string()))
    }).collect();
    let start = Instant::now();
    let mut out = String::new();
    for batch in rows.chunks(32) {
        let texts: Vec<&str> = batch.iter().map(|r| r.2.as_str()).collect();
        let enc = tokenizer.encode_batch(texts, true).map_err(|e| e.to_string())?;
        let ids: Vec<Tensor> = enc.iter().map(|e| Tensor::new(e.get_ids(), &device)).collect::<Result<_, _>>()?;
        let masks: Vec<Tensor> = enc.iter().map(|e| Tensor::new(e.get_attention_mask(), &device)).collect::<Result<_, _>>()?;
        let ids = Tensor::stack(&ids, 0)?;
        let mask = Tensor::stack(&masks, 0)?;
        let types = ids.zeros_like()?;
        let hidden = model.forward(&ids, &types, Some(&mask))?;
        // Mean over the real tokens, then unit length.
        let m = mask.to_dtype(DType::F32)?.unsqueeze(2)?;
        let summed = hidden.broadcast_mul(&m)?.sum(1)?;
        let counts = m.sum(1)?;
        let mean = summed.broadcast_div(&counts)?;
        let norm = mean.sqr()?.sum_keepdim(1)?.sqrt()?;
        let unit = mean.broadcast_div(&norm)?.to_vec2::<f32>()?;
        for (r, v) in batch.iter().zip(unit) {
            out += &format!("{}\t{}\t{}\n", r.0, r.1, v.iter().map(|x| format!("{:.6}", x)).collect::<Vec<_>>().join(","));
        }
    }
    let secs = start.elapsed().as_secs_f64();
    std::fs::write(output, out)?;
    eprintln!("{} texts embedded in {:.2} s on {:?}", rows.len(), secs, device);
    Ok(())
}
