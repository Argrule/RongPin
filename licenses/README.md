# 第三方组件与许可证说明

RongPin 内置了以下开源模型与本地推理运行库，均未经修改直接集成。返回 [项目主页说明](../README.md)。

---

## PaddleOCR（文字检测与识别模型）

RongPin 使用 [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) 的中英文 **PP-OCRv4** 检测与识别模型。内置的 ONNX 模型文件提取自 [RapidOCR 1.4.4](https://pypi.org/project/rapidocr-onnxruntime/1.4.4/) 并原样嵌入可执行程序，识别字符词表直接读取自模型元数据。

- **开源协议**：[Apache License 2.0](PaddleOCR-LICENSE)

| 文件名 | 用途 | SHA-256 校验值 |
| :--- | :--- | :--- |
| `rapidocr_onnxruntime-1.4.4-py3-none-any.whl` | 上游转换分发包 | `971d7d5f223a7a808662229df1ef69893809d8457d834e6373d3854bc1782cbf` |
| `ch_PP-OCRv4_det_infer.onnx` | 文本框检测模型 | `d2a7720d45a54257208b1e13e36a8479894cb74155a5efe29462512d42f49da9` |
| `ch_PP-OCRv4_rec_infer.onnx` | 文字内容识别模型 | `48fc40f24f6d2a207a2b1091d3437eb3cc3eb6b676dc3ef9c37384005483683b` |

---

## ONNX Runtime（本地推理引擎）

Windows x64 平台的 CPU 推理动态库原样提取自 [Microsoft ONNX Runtime 1.22.0](https://pypi.org/project/onnxruntime/1.22.0/)；macOS 构建脚本从对应架构的 [ONNX Runtime 1.23.2](https://pypi.org/project/onnxruntime/1.23.2/) 官方分发包中提取原生运行库，各平台归档包校验值固定在源码仓库的 [`scripts/runtime.py`](https://github.com/Argrule/RongPin/blob/main/scripts/runtime.py) 中。Rust 侧绑定通过 [`ort 2.0.0-rc.10`](https://docs.rs/ort/2.0.0-rc.10/ort/) 调用。

- **开源协议**：[MIT License](onnxruntime-LICENSE) 及 [第三方声明（ThirdPartyNotices）](onnxruntime-ThirdPartyNotices.txt)

| 文件名 | 说明 | SHA-256 校验值 |
| :--- | :--- | :--- |
| `onnxruntime-1.22.0-cp312-cp312-win_amd64.whl` | Windows x64 官方分发包 | `c0d534a43d1264d1273c2d4f00a5a588fa98d21117a3345b7104fa0bbcaadb9a` |
| `onnxruntime.dll` | Windows x64 核心推理库 | `013017fa3ce78faf9d7144b35fe5369668eacd39420f228dcdb1aae6195f47d0` |
| `onnxruntime_providers_shared.dll` | Windows x64 共享执行提供程序库 | `a59d755a2022981337dbd584bd02c030f08b8f9ce9b924440865f30d7a57e3de` |
