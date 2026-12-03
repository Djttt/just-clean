# 性能基准（Sprint 7）

两个 `#[ignore]` 基准测试，发布前 / 性能回归时手动跑：

```bash
cargo test --release -p scanner -p duplicate -- --ignored --nocapture
```

## 最近一次运行

- 机器：Linux x86_64 开发沙箱（SATA SSD 级 I/O），`--release`，2026-12-03
- 结果：

| 基准 | 数据量 | 耗时 | 吞吐 / 内存 |
|---|---|---|---|
| `bench_scan_20k_files`（scanner） | 40 目录 × 500 文件 × 512 B | 扫描 82 ms（树构建 833 ms 为一次性建目录成本） | ≈243,000 files/s，峰值 RSS 11 MB |
| `bench_sha256_64mb`（duplicate） | 64 MiB 单文件 | 0.06 s | ≈1,160 MiB/s（流式读，页缓存热） |

参考（历史实测，非正式基准）：真实 `~/.cache` 约 47.8 万文件，debug 构建全量扫描 ≈5.7 s。

## 解读与阈值

- 扫描路径是 `WalkDir(follow_links=false)` + 每文件一次 `metadata`；
  符号链接目录成环时靠不跟随链接天然终止（有单测保证）。
- 断言阈值故意宽松（scan < 60s、hash < 120s）：CI/慢盘上只抓数量级
  回归（比如意外 O(n²) 或全量重读），不抓抖动。
- 冷缓存下 sha256 吞吐受磁盘限制，会明显低于上面的热缓存数字。

## 新增基准的约定

放各自 crate 的 `tests` 模块里，`#[test] #[ignore = "性能基准：手动/发布前运行"]`，
数据树写 crate 自己的 `target/jc-*`（不用 /tmp），`println!` 以 `BENCH` 开头。
