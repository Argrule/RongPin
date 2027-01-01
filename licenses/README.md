# Third-party components

## PaddleOCR

RongPin uses the Chinese PP-OCRv4 detection and recognition models from [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR). The ONNX conversions were obtained from [RapidOCR 1.4.4](https://pypi.org/project/rapidocr-onnxruntime/1.4.4/) and embedded unchanged. The recognition vocabulary comes from the model metadata. See [Apache License 2.0](PaddleOCR-LICENSE).

| File | SHA-256 |
| --- | --- |
| rapidocr_onnxruntime-1.4.4-py3-none-any.whl | 971d7d5f223a7a808662229df1ef69893809d8457d834e6373d3854bc1782cbf |
| ch_PP-OCRv4_det_infer.onnx | d2a7720d45a54257208b1e13e36a8479894cb74155a5efe29462512d42f49da9 |
| ch_PP-OCRv4_rec_infer.onnx | 48fc40f24f6d2a207a2b1091d3437eb3cc3eb6b676dc3ef9c37384005483683b |

## ONNX Runtime

The Windows x64 CPU libraries were extracted unchanged from [Microsoft ONNX Runtime 1.22.0](https://pypi.org/project/onnxruntime/1.22.0/). See the [MIT license](onnxruntime-LICENSE) and [third-party notices](onnxruntime-ThirdPartyNotices.txt). The macOS build helper extracts the native library from the architecture-specific [ONNX Runtime 1.23.2 wheels](https://pypi.org/project/onnxruntime/1.23.2/). Archive hashes are pinned in [scripts/runtime.py](../scripts/runtime.py). Rust integration uses [ort 2.0.0-rc.10](https://docs.rs/ort/2.0.0-rc.10/ort/).

| File | SHA-256 |
| --- | --- |
| onnxruntime-1.22.0-cp312-cp312-win_amd64.whl | c0d534a43d1264d1273c2d4f00a5a588fa98d21117a3345b7104fa0bbcaadb9a |
| onnxruntime.dll | 013017fa3ce78faf9d7144b35fe5369668eacd39420f228dcdb1aae6195f47d0 |
| onnxruntime_providers_shared.dll | a59d755a2022981337dbd584bd02c030f08b8f9ce9b924440865f30d7a57e3de |
