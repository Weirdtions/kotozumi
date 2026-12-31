"""Optional CPU comparison for generated OCR pages. See docs/OCR_BENCHMARK.md."""

import argparse
import json
import time
from pathlib import Path

import cv2
from rapidocr import LangRec, ModelType, OCRVersion, RapidOCR

parser = argparse.ArgumentParser()
parser.add_argument("version", choices=["4", "6"])
parser.add_argument("folder", type=Path)
args = parser.parse_args()
params = {
    "Global.use_cls": False,
    "EngineConfig.onnxruntime.intra_op_num_threads": 3,
    "EngineConfig.onnxruntime.inter_op_num_threads": 1,
}
if args.version == "4":
    params.update(
        {
            "Rec.lang_type": LangRec.JAPAN,
            "Rec.ocr_version": OCRVersion.PPOCRV4,
            "Rec.model_type": ModelType.MOBILE,
            "Det.ocr_version": OCRVersion.PPOCRV4,
            "Det.model_type": ModelType.MOBILE,
        }
    )
engine = RapidOCR(params=params)
root = args.folder
rows = []
engine(cv2.imread(str(root / "0.png")))
for name in (root / "cases").read_text().splitlines():
    img = cv2.imread(str(root / name))
    start = time.perf_counter()
    result = engine(img)
    rows.append(
        {
            "ms": round((time.perf_counter() - start) * 1000),
            "lines": list(result.txts or []),
        }
    )
(root / f"paddle{args.version}.json").write_text(json.dumps(rows))
