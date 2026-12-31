# Mote's YOLO worker: auto-label, train and export with Ultralytics on this PC.
# Prints one JSON object per line, prefixed with "MOTE ", for the app to read.
import json
import os
import sys
import time


def out(**k):
    print("MOTE " + json.dumps(k), flush=True)


def best_device():
    """NVIDIA CUDA, then Apple Metal (MPS), then the CPU."""
    import torch
    if torch.cuda.is_available():
        return "cuda"
    if getattr(torch.backends, "mps", None) and torch.backends.mps.is_available():
        return "mps"
    return "cpu"


def main():
    args = json.loads(sys.argv[1])
    from ultralytics import YOLO, settings

    # No analytics or update checks; Mote runs offline.
    settings.update({"sync": False})
    task = args["task"]
    device = best_device()
    yolo_device = 0 if device == "cuda" else device
    if task in ("predict", "train", "asr_train"):
        out(type="device", device=device)
    if task == "predict":
        model = YOLO(args["model"])
        names = model.names
        for path in args["images"]:
            r = model.predict(path, conf=args.get("conf", 0.25), imgsz=args.get("imgsz", 640), device=yolo_device, verbose=False)[0]
            boxes = [[names[int(c)], *[round(float(v), 5) for v in b]] for c, b in zip(r.boxes.cls.tolist(), r.boxes.xywhn.tolist())]
            out(type="pred", image=os.path.basename(path), boxes=boxes)
    elif task == "train":
        model = YOLO(args["model"])
        state = {"batch": 0, "last": 0.0}

        def epoch_start(trainer):
            state["batch"] = 0

        def batch_end(trainer):
            state["batch"] += 1
            now = time.time()
            if now - state["last"] > 1.0:
                state["last"] = now
                t = getattr(trainer, "tloss", None)
                try:
                    loss = float(sum(t.values())) if isinstance(t, dict) else float(t.sum())
                except Exception:
                    loss = None
                out(type="batch", epoch=trainer.epoch + 1, epochs=trainer.epochs, batch=state["batch"], batches=len(trainer.train_loader), loss=loss)

        def epoch_end(trainer):
            m = trainer.metrics or {}
            out(type="epoch", epoch=trainer.epoch + 1, epochs=trainer.epochs,
                map50=m.get("metrics/mAP50(B)"), map=m.get("metrics/mAP50-95(B)"),
                precision=m.get("metrics/precision(B)"), recall=m.get("metrics/recall(B)"))

        model.add_callback("on_train_epoch_start", epoch_start)
        model.add_callback("on_train_batch_end", batch_end)
        model.add_callback("on_fit_epoch_end", epoch_end)
        model.train(data=args["data"], epochs=args["epochs"], imgsz=args["imgsz"], batch=args.get("batch", 8) * (2 if device == "cuda" else 1),
                    device=yolo_device, project=args["project"], name="run", exist_ok=True, plots=False,
                    workers=0, amp=device == "cuda", verbose=False, patience=max(10, args["epochs"] // 3))
        out(type="trained", best=str(model.trainer.best), last=str(model.trainer.last))
    elif task == "export":
        model = YOLO(args["model"])
        path = model.export(format=args["format"], imgsz=args.get("imgsz", 640), device="cpu")
        out(type="exported", path=str(path))
    elif task == "asr_fetch":
        from huggingface_hub import snapshot_download
        snapshot_download(args["repo"], local_dir=args["dir"], allow_patterns=["*.json", "*.txt", "*.safetensors"])
        out(type="fetched", dir=args["dir"])
    elif task == "asr_train":
        asr_train(args, device)
    elif task == "check":
        import torch
        import ultralytics
        out(type="check", ultralytics=ultralytics.__version__, torch=torch.__version__)


def read_wav(path):
    import wave
    import numpy as np
    with wave.open(path, "rb") as w:
        if w.getframerate() != 16000 or w.getsampwidth() != 2:
            raise ValueError(f"{os.path.basename(path)} is not 16 kHz 16-bit audio")
        pcm = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16).astype(np.float32) / 32768.0
        if w.getnchannels() > 1:
            pcm = pcm.reshape(-1, w.getnchannels()).mean(axis=1)
    return pcm


def words(text):
    import re
    return re.sub(r"[^\w\s']", " ", text.lower()).split()


def wer(refs, hyps):
    """Word error rate: word-level edit distance over all reference words."""
    errors = total = 0
    for r, h in zip(refs, hyps):
        r, h = words(r), words(h)
        d = list(range(len(h) + 1))
        for i in range(1, len(r) + 1):
            prev, d[0] = d[0], i
            for j in range(1, len(h) + 1):
                cur = min(d[j] + 1, d[j - 1] + 1, prev + (r[i - 1] != h[j - 1]))
                prev, d[j] = d[j], cur
        errors += d[len(h)]
        total += len(r)
    return errors / max(total, 1)


def asr_train(args, device="cpu"):
    import random
    import torch
    from transformers import WhisperForConditionalGeneration, WhisperProcessor

    torch.set_num_threads(max(1, os.cpu_count() or 4))
    base, lang = args["base"], args.get("lang") or None
    proc = WhisperProcessor.from_pretrained(base)
    model = WhisperForConditionalGeneration.from_pretrained(base).to(device)
    model.generation_config.forced_decoder_ids = None
    model.config.forced_decoder_ids = None
    tok = proc.tokenizer
    tok.set_prefix_tokens(language=lang, task="transcribe", predict_timestamps=False)
    clips = [c for c in args["clips"] if c["text"].strip()]
    random.Random(7).shuffle(clips)
    # Hold out about 10% to measure accuracy before and after training.
    n_val = 0 if len(clips) < 5 else max(1, len(clips) // 10)
    val, train = clips[:n_val], clips[n_val:]
    if not val:
        val = train[: min(4, len(train))]
    audio = {c["wav"]: read_wav(c["wav"]) for c in clips}
    feats = lambda batch: proc.feature_extractor([audio[c["wav"]] for c in batch], sampling_rate=16000, return_tensors="pt").input_features.to(device)
    gen_kwargs = {"task": "transcribe", "max_new_tokens": 200}
    if lang:
        gen_kwargs["language"] = lang

    def evaluate(phase):
        model.eval()
        hyps = []
        with torch.no_grad():
            for i in range(0, len(val), 8):
                batch = val[i:i + 8]
                ids = model.generate(feats(batch), **gen_kwargs)
                hyps += tok.batch_decode(ids, skip_special_tokens=True)
                out(type="eval", phase=phase, done=min(i + 8, len(val)), total=len(val))
        return wer([c["text"] for c in val], hyps), hyps

    before, _ = evaluate("before")
    out(type="baseline", wer=before, clips=len(val))
    if args.get("freeze_encoder"):
        for p in model.model.encoder.parameters():
            p.requires_grad = False
    start_id = model.config.decoder_start_token_id
    labels_for = {}
    for c in train:
        ids = tok(c["text"].strip()).input_ids
        if ids and ids[0] == start_id:
            ids = ids[1:]
        labels_for[c["wav"]] = ids[:440]
    opt = torch.optim.AdamW([p for p in model.parameters() if p.requires_grad], lr=args["lr"], weight_decay=0.01)
    epochs, bs = args["epochs"], args.get("batch", 8)
    steps = (len(train) + bs - 1) // bs
    total = epochs * steps
    sched = torch.optim.lr_scheduler.LambdaLR(opt, lambda s: min(1.0, (s + 1) / max(1, total // 10)) * max(0.05, 1 - s / max(1, total)))
    last = 0.0
    for epoch in range(epochs):
        model.train()
        random.Random(epoch).shuffle(train)
        for step in range(steps):
            batch = train[step * bs:(step + 1) * bs]
            n = max(len(labels_for[c["wav"]]) for c in batch)
            labels = torch.full((len(batch), n), -100, dtype=torch.long)
            for i, c in enumerate(batch):
                ids = labels_for[c["wav"]]
                labels[i, :len(ids)] = torch.tensor(ids)
            loss = model(input_features=feats(batch), labels=labels.to(device)).loss
            loss.backward()
            torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
            opt.step()
            sched.step()
            opt.zero_grad()
            if time.time() - last > 1.0 or step == steps - 1:
                last = time.time()
                out(type="step", epoch=epoch + 1, epochs=epochs, step=step + 1, steps=steps, loss=float(loss))
    after, hyps = evaluate("after")
    out(type="result", before=before, after=after, examples=[{"text": c["text"], "heard": h} for c, h in list(zip(val, hyps))[:5]])
    os.makedirs(args["out"], exist_ok=True)
    write_ggml(model.to("cpu"), proc, base, os.path.join(args["out"], "model.bin"))
    out(type="converted", path=os.path.join(args["out"], "model.bin"))


# Hugging Face Whisper -> whisper.cpp ggml, following whisper.cpp's convert-h5-to-ggml.py (MIT).
GGML_NAMES = {
    "self_attn.k_proj": "attn.key", "self_attn.q_proj": "attn.query", "self_attn.v_proj": "attn.value",
    "self_attn.out_proj": "attn.out", "self_attn_layer_norm": "attn_ln", "encoder_attn.q_proj": "cross_attn.query",
    "encoder_attn.v_proj": "cross_attn.value", "encoder_attn.out_proj": "cross_attn.out",
    "encoder_attn_layer_norm": "cross_attn_ln", "fc1": "mlp.0", "fc2": "mlp.2", "final_layer_norm": "mlp_ln",
    "encoder.layer_norm.bias": "encoder.ln_post.bias", "encoder.layer_norm.weight": "encoder.ln_post.weight",
    "encoder.embed_positions.weight": "encoder.positional_embedding", "decoder.layer_norm.bias": "decoder.ln.bias",
    "decoder.layer_norm.weight": "decoder.ln.weight", "decoder.embed_positions.weight": "decoder.positional_embedding",
    "decoder.embed_tokens.weight": "decoder.token_embedding.weight",
}


def bytes_to_unicode():
    bs = list(range(ord("!"), ord("~") + 1)) + list(range(ord("¡"), ord("¬") + 1)) + list(range(ord("®"), ord("ÿ") + 1))
    cs, n = bs[:], 0
    for b in range(2 ** 8):
        if b not in bs:
            bs.append(b)
            cs.append(2 ** 8 + n)
            n += 1
    return dict(zip(bs, [chr(c) for c in cs]))


def write_ggml(model, proc, base, path):
    import struct
    import numpy as np
    h = model.config
    vocab = json.load(open(os.path.join(base, "vocab.json"), encoding="utf8"))
    # Slaney mel filters, the same values as openai/whisper's mel_filters.npz.
    filters = np.asarray(proc.feature_extractor.mel_filters, dtype=np.float32).T
    with open(path, "wb") as f:
        max_len = getattr(h, "max_length", None) or h.max_target_positions
        for v in [0x67676D6C, h.vocab_size, h.max_source_positions, h.d_model, h.encoder_attention_heads, h.encoder_layers,
                  int(max_len), h.d_model, h.decoder_attention_heads, h.decoder_layers, h.num_mel_bins, 1]:
            f.write(struct.pack("i", v))
        f.write(struct.pack("ii", *filters.shape))
        f.write(filters.astype(np.float32).tobytes())
        decoder = {v: k for k, v in bytes_to_unicode().items()}
        f.write(struct.pack("i", len(vocab)))
        for key, _ in sorted(vocab.items(), key=lambda x: x[1]):
            text = bytes(decoder[c] for c in key)
            f.write(struct.pack("i", len(text)))
            f.write(text)
        for src, tensor in model.state_dict().items():
            if src == "proj_out.weight":
                continue
            nn = src.split(".")[1:]
            if nn[1] == "layers":
                nn[1] = "blocks"
                key = ".".join(nn[3:-1])
                mapped = ("attn.key" if nn[0] == "encoder" else "cross_attn.key") if key == "encoder_attn.k_proj" else GGML_NAMES[key]
                name = ".".join(nn[:3] + [mapped] + nn[-1:])
            else:
                name = ".".join(nn)
                name = GGML_NAMES.get(name, name)
            data = tensor.detach().squeeze().float().numpy()
            if name in ("encoder.conv1.bias", "encoder.conv2.bias"):
                data = data.reshape(data.shape[0], 1)
            small = data.ndim < 2 or name in ("encoder.conv1.bias", "encoder.conv2.bias", "encoder.positional_embedding", "decoder.positional_embedding")
            data = data.astype(np.float32 if small else np.float16)
            enc = name.encode("utf-8")
            f.write(struct.pack("iii", data.ndim, len(enc), 0 if small else 1))
            for i in range(data.ndim):
                f.write(struct.pack("i", data.shape[data.ndim - 1 - i]))
            f.write(enc)
            f.write(data.tobytes())


if __name__ == "__main__":
    try:
        main()
    except Exception as e:  # report every failure to the app as text
        out(type="error", text=f"{type(e).__name__}: {e}")
        sys.exit(1)
