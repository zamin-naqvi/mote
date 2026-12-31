# Mote's YOLO worker: auto-label, train and export with Ultralytics on this PC.
# Prints one JSON object per line, prefixed with "MOTE ", for the app to read.
import json
import os
import sys
import time


def out(**k):
    print("MOTE " + json.dumps(k), flush=True)


def main():
    args = json.loads(sys.argv[1])
    from ultralytics import YOLO, settings

    # No analytics or update checks; Mote runs offline.
    settings.update({"sync": False})
    task = args["task"]
    if task == "predict":
        model = YOLO(args["model"])
        names = model.names
        for path in args["images"]:
            r = model.predict(path, conf=args.get("conf", 0.25), imgsz=args.get("imgsz", 640), device="cpu", verbose=False)[0]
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
        model.train(data=args["data"], epochs=args["epochs"], imgsz=args["imgsz"], batch=args.get("batch", 8),
                    device="cpu", project=args["project"], name="run", exist_ok=True, plots=False,
                    workers=0, amp=False, verbose=False, patience=max(10, args["epochs"] // 3))
        out(type="trained", best=str(model.trainer.best), last=str(model.trainer.last))
    elif task == "export":
        model = YOLO(args["model"])
        path = model.export(format=args["format"], imgsz=args.get("imgsz", 640), device="cpu")
        out(type="exported", path=str(path))
    elif task == "check":
        import torch
        import ultralytics
        out(type="check", ultralytics=ultralytics.__version__, torch=torch.__version__)


if __name__ == "__main__":
    try:
        main()
    except Exception as e:  # report every failure to the app as text
        out(type="error", text=f"{type(e).__name__}: {e}")
        sys.exit(1)
