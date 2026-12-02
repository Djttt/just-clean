//! ONNX Runtime 推理（`onnx` feature）。薄包装：加载模型 + 前向。
//! 默认关闭以保持构建精简与离线可用；启用：`cargo check --features onnx`。

use std::path::Path;

use ort::environment::Environment;

/// ort 会话包装（模型 = 文件分类小模型，输入定长 float32 特征向量）。
pub struct OrtClassifier {
    _env: Environment,
    session: ort::session::Session,
}

impl OrtClassifier {
    /// 初始化 ORT 环境并从 `.onnx` 文件加载会话。
    pub fn load(model_path: &Path) -> Result<Self, String> {
        let env = ort::environment::init()
            .build()
            .map_err(|e| e.to_string())?;
        let session = ort::session::Session::builder(&env)
            .map_err(|e| e.to_string())?
            .commit_from_file(model_path)
            .map_err(|e| e.to_string())?;
        Ok(OrtClassifier { _env: env, session })
    }

    /// 单次前向：float32 特征 → 输出数组（通常为一组类别概率）。
    pub fn run(&mut self, features: &[f32]) -> Result<Vec<f32>, String> {
        let shape = [1usize, features.len()];
        let input = ort::value::Tensor::from_array((shape, features.to_vec()))
            .map_err(|e| e.to_string())?;
        let outputs = self
            .session
            .run(ort::inputs![input])
            .map_err(|e| e.to_string())?;
        let first = outputs
            .values()
            .next()
            .ok_or_else(|| "模型没有输出".to_string())?;
        let arr = first
            .try_extract_array::<f32>()
            .map_err(|e| e.to_string())?;
        Ok(arr.iter().copied().collect())
    }
}
