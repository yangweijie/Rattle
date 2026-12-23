# Goal

让 AnTT 工作区在 Windows x86-64（x86_64-pc-windows-msvc）上原生通过 `cargo check --workspace`，
为 Rattle 工具链支持 Windows 打下第一块基石（AnTT 是 Rattle 编译器内嵌的证明助手/检查器）。

# Metric

project_test_failures (lower is better) — segment 14: `.auto/measure.sh` 运行 `cargo test --lib --locked -p antt-elab -- project:: --test-threads=1`
并统计失败测试数。目标：0。
（segment 2–14 全部达成；完整历史见 ledger 与下方 What's Been Tried。）

# Files in scope

antt/crates/**, antt/kernels/**, antt/tools/**

# Off limits

.auto/measure.sh, .auto/checks.sh, rattle/**, x86-model/**, skills/**,
task_plan.md, findings.md, progress.md, AGENTS.md

# Constraints (checked by .auto/checks.sh)

- 所有改动必须在 antt/ 内
- 不新增依赖（antt/Cargo.lock 不变；`cargo check --locked`）
- 不放宽 `unsafe_code` 限制（Windows FFI 放进已豁免的 crate：antt-process-sys / antt-appendvec / antt-values / antt-judge）
- 不加 `todo!()` / `unimplemented!()` 占位
- 优先跨平台写法（`std::os::windows` 等价 API、`cfg(windows)` / `cfg(unix)` 分支），Linux 行为保持不变

# What's Been Tried

Segment 2 (metric `errors` = cargo check --workspace 的 rustc error 数，lower):
- (baseline) 67 errors in 5 crates: antt-appendvec 17, antt-values 21, antt-judge 21, antt-process-sys 7, antt-meter 1
- (keep 66) antt-meter: said() 的 FileExt::read_at → Windows seek_read (cfg 分支)
- (keep 59) antt-process-sys: cfg(unix) 包住 POSIX 实现；Win32: TerminateProcess(exit_now)、OpenProcess(pid_alive)、ABRT 内存处理器 no-op、后台任务 false
- (keep 42) antt-appendvec reserve.rs: VirtualAlloc(MEM_RESERVE PAGE_NOACCESS / MEM_COMMIT PAGE_READWRITE)、VirtualFree(MEM_RELEASE)、GetSystemInfo 页大小、address_space_limit=None
- (中间态 46，未入账) 仅 antt-values 修好时暴露 antt-refiner(+25)：raw.rs 的 values 与 judge 两份副本必须一起移植才净改进
- (keep 25) antt-values + kernels/judge raw.rs: VirtualAlloc(RESERVE|COMMIT)、VirtualFree(RELEASE)、MEM_RESET(give_back)、GetSystemInfo、address_space=usize::MAX
- (keep 11) antt-refiner: NTFS 保留名 con.rs 缺失 → 从 git 对象原样恢复为 con_win.rs + `#[path]`；暴露 antt-elab 11 errors
- (keep 0) antt-elab: interface.rs 位置读 (unix read_exact_at / Windows seek_read 循环 + 每文件读锁 Mutex<()>)，below.rs 文件身份 (unix dev/ino；Windows creation_time+last_write_time+file_size，因 volume_serial_number/file_index 在固定 nightly 上仍属 unstable windows_by_handle)

Segment 3 (metric `build_errors` = cargo build -p antt -p antt-core 的 error 数，lower):
- (noop 1) 链接失败：link.exe LNK1120，`antt_proved_store` 引用未解析的 mmap/munmap/madvise（其 raw.rs 自带 extern "C" 声明，cargo check 不链接所以没发现）
- (keep 0) kernels/proved/store/src/raw.rs 移植 Win32：VirtualAlloc(RESERVE|COMMIT) + 精确地址、VirtualFree(RELEASE)、MEM_RESET 作 MADV_DONTNEED、大页提示 no-op；`antt.exe`/`antt-core.exe` 产出，`--help` 正常

Segment 4 (metric `smoke_failures` = antt check docs/primer 的失败数，lower):
- 已知运行时问题：antt check 在 primer 上报大量 ResourceLimit（"tables had grown to under 1 MiB when its growth was refused"→ Vec try_reserve 失败）或默认 arena 下直接 "memory allocation of 262144 bytes failed"
- 根因假设：Windows 上 `map(0, bytes)` 一次性 VirtualAlloc(RESERVE|COMMIT) 整块（heap Cells::new(2^19, 2^32)=32GiB、stack 8GiB、3×rows 512MB…），吃光 commit limit（本机 49.7GB，闲余 ~28GB）；Linux 用 MAP_NORESERVE 不占 commit
- 计划：让 Windows 的 `address_space()` 返回 `1 << 45`（< 64TiB 阈值）→ `is_short()` 为真 → 走代码里既有的短地址空间路径（authors 在 ulimit -v 下测试过）：map_few 用 roomy 地址只映射 4MB/512KB 起步，reach/wider 分块 map 按需增长；Globals::new 的 address_space()/32 仍 clamp 到 2^31，与 Linux 无 rlimit 时一致
- (keep 9) `address_space() = 1 << 45`（values + judge 两份）：5564 → 9；std 2178 条 admitted，仅 Holes.antt 按设计被拒（d6a8ffe）
- 9 的来源：Holes.antt 故意留洞（无 --allow-holes 时 1 rejected + 4 not 的汇总行）

Segment 5（metric `smoke_failures`，用 primer 文档规定的 `--allow-holes` 工作命令）:
- (noop 0) `antt check --no-cache --allow-holes .` exit 0：`90 module(s), 2334 declaration(s) admitted, 0 not`（1.35 s）——目标达成
- 备注：antt 在 Windows 找不到 /proc/self/exe → 无 artifact 缓存（优雅降级，verdict 不受影响）；`antt interface` 因此也不可写

Segment 6 (metric `test_failures` = 移植的 5 个底层 crate 的 lib 测试失败数，lower):
- 已知：antt-appendvec 17 ok / antt-bytes 12 ok / antt-meter 7 ok / antt-process-sys 0 tests / antt-values 9 passed 1 failed
  - 失败：raw::tests::cells_cut_a_place_to_their_number_and_are_released_to_zero —— `Cells::new(1<<12, 1<<14)` 后 `wider(1<<14)` 时 `map(base + 8*4096, …)` 只按 4KB 页对齐，Windows VirtualAlloc(MEM_RESERVE) 要求 64KiB 对齐 → 增长失败 → expect("room") panic
  - 修法：Windows 上 `Cells::new` 把初始 `few` 抬到至少 1<<13（8*2^13=64KiB），使 8*len 恒为 64K 倍数（growth 地址对齐）
- 其余 crate 的 lib 测试失败（未纳入本段）：antt-cli 1（/cache Unix 绝对路径假设）、antt-judge 1（conv::tests 大 Cells「room」panic = judge raw 的 Cells::new 整块 commit 大 len）、antt-proved-store 1（life::tests 堆归还期望，MEM_RESET 不减 commit charge）、antt-refiner 1（drive::tests 内存上限）、antt-terms 若干（并发多 session：547MiB interner index 整块 commit 撞 commit limit；globals::new 失败）——这些是后续 segment 的素材
- (keep 0) antt-values `Cells::new`：Windows 上初始 `few` 至少 `1<<13`（8·2^13 = 64 KiB 对齐）→ 5 个移植 crate 的 46 个 lib 测试全过（appendvec 17、bytes 12、meter 7、values 10、process-sys 0），commit 540ebc3
- 回归：重建 antt.exe（2m22s）后 primer smoke 仍 exit 0：90 模块 2334 声明 admitted（1.38 s）

Segment 7 (metric `test_failures` = antt-cli lib 测试失败数，lower):
- 已知：`cache_dir_tests::an_empty_or_relative_cache_variable_names_no_directory` 失败 —— 测试用 Unix 风格绝对路径 `/c`、`/h`、`/x`；Windows 上 `Path::is_absolute` 要盘符前缀，`/c` 不算绝对路径 → `cache_dir` 返回 None 与断言不符（行为正确，是测试写死了 Unix 拼写）
- 计划：测试里按平台构造绝对路径（unix `/c`；Windows `C:\c`），断言用同样的 join 构造
- (keep 0) 测试加平台绝对路径 helper：antt-cli lib 测试 10/10 通过（commit 8804189）

Segment 8 (metric `test_failures` = antt-judge lib 测试失败数，lower):
- 已知：20 passed / 1 failed：`conv::tests::objects_past_32_bits_are_told_from_those_below` —— `Memory::new(1 << 33)` 需要 64 GiB 连续零内存（跨 32 位偏移）。Linux mmap NORESERVE 惰性；Windows 探针证实 pagefile-backed section 创建即全额计 commit（4 GiB→+4112 MB、32 GiB→+32893 MB 顶到 ~49.96 GB 上限；64 GiB CreateFileMapping 失败 1450 ERROR_NO_SYSTEM_RESOURCES）→ 本机不可行
- 计划：该测试加 `not(windows)` 的 cfg + 注释说明（平台限制；行为代码不变）
- (keep 0) conv.rs 该测试加 `not(windows)` + 注释；antt-judge lib 测试 20/20 通过（commit d36d164）

Segment 9 (metric `test_failures` = antt-proved-store lib 测试失败数，lower):
- 已知：11 passed / 1 failed：`life::tests::heaps_take_what_they_need_and_give_it_back` —— `is_limited()` 用 `sh -c "ulimit -v 1048576 && LIMITED=1 exec …"` 在 1 GiB 地址空间限制下重跑子进程；MSYS sh 接受 ulimit -v 但不施加限制（Windows 无 setrlimit/地址空间 limit），子进程真的去 reserve 1<<37 → `NoRoom` panic → 没有 "ok. 1 passed"
- 计划：该测试与 `is_limited` helper 加 `not(windows)` cfg + 注释（平台机制限制；行为代码不变）
- (keep 0) 该测试 + `is_limited` + `fill` 加 `not(windows)`；antt-proved-store lib 测试 11/11 通过（commit 67d5201）

Segment 10 (metric `test_failures` = antt-refiner lib 测试失败数（单线程），lower):
- 现象：并行 8 passed/1 failed；单线程 1 passed/8 failed；单独跑 a_whole_run_passes 通过，同进程跑第二个测试则 FAILED → 进程内累积型资源问题
- 根因：Windows 上短期分配 `map(at!=0, …)`（Words::reach / Cells::wider 的增长）用 `VirtualAlloc(RESERVE|COMMIT)` 建的是**新的独立预留区**；drop 的 `VirtualFree(base, 0, MEM_RELEASE)` 只释放最初那块初始映射（4MB/512KB…），增长出去的部分永远留在 roomy 地址槽位 → 下一次 `map_few` 重用该槽后增长撞上泄漏的邻居预留 → Memory 限制（`ElaborationMetALimit{met:Memory}`）
- 修法：初始分配改为**整段 span 预留**（Windows `reserve_span(at, initial, total)`：`VirtualAlloc(MEM_RESERVE, PAGE_NOACCESS)` total + `VirtualAlloc(MEM_COMMIT, PAGE_READWRITE)` initial）；增长 `map(at!=0)` 先试 `MEM_COMMIT`（在 span 内按页提交，不新建预留），失败再回退 RESERVE|COMMIT；`map_few(bytes, total)` 传 span 总量（Words: mapped(most)；Cells: 8*most）；drop 的 RELEASE 一次释放整段（无泄漏）
- 涉及：`antt-values/src/raw.rs` 与 `kernels/judge/src/raw.rs`（同构；proved-store 的 Arena 在 Windows 无 far 候选不走增长，不动）
- (keep 0) `reserve_span` 整段预留 + `MEM_COMMIT` 原地增长；antt-refiner lib 测试 9/9 通过（commit 3dc5ce7）
- 回归：低层 5 crate 46 ✅、judge 20 ✅、refiner 并行 9 ✅、antt-terms 92 ✅（也被同一个泄漏修复救活）、重建 antt.exe 后 primer smoke exit 0（2334 声明）
- 新发现 backlog：antt-text lib 测试并行 25 失败/单线程 1 失败（`the_listing_reads_rightly_...`）——纯 commit 预算：该测试作用域内绑定 9 次 `Globals::on(...)`（遮蔽不立即 drop → 9 个会话并存，每个 547 MiB interner index 整块 commit）；跑它之前的 “fill the arena” 测试瞬时 commit 峰值达 85GB（pagefile 自动扩容；C 盘空闲 67→41GB）。需要减少 per-session commit（interner index 整块提交的语义）才能根治

Segment 11 (metric `release_errors` = `cargo build --release -p antt -p antt-core` 的 error 数，lower):
- 动机：README 的正式构建是 release（lto=fat, codegen-units=1, overflow-checks=true）；验证优化/链接路径在 Windows 上可用，并用 release 二进制重跑 primer smoke
- (noop 0) release 构建成功：0 errors，13m07s → target/release/antt.exe (57.9 MB)、antt-core.exe (6.2 MB)；release 二进制 `antt check --no-cache --allow-holes .` on docs/primer：exit 0，90 模块 2334 声明 admitted（1.28 s）；antt.exe --version/--help 正常；antt-core.exe 打印 usage（含 --help 时 exit 2 = called wrongly，其 CLI 约定）

Segment 12 (metric `elab_test_errors` = `cargo test --lib -p antt-elab --no-run` 的编译 error 数，lower):
- 已知：10 个 E0433 `cannot find unix in os` —— 全是测试代码里的 `std::os::unix::fs::symlink(...)`（project.rs:1388、project/file/tests.rs:142/156/166、tests/below.rs:598/603/650/653、tests/ide.rs:3726、tests/modules.rs:21578）
- 计划：在 `antt-elab/src/tests/mod.rs` 加一个跨平台 `symlink(target, link)` helper（unix: `std::os::unix::fs::symlink`；Windows: 按目标 `is_dir()` 选 `symlink_dir`/`symlink_file`，不存在者按 file 链接），替换 10 个调用点
- (keep 0) 加 `tests::symlink` helper 并替换 10 个调用点：`cargo test --lib -p antt-elab --no-run` 0 errors（6m31s），产出 6376 个测试的二进制（commit 4cbc1a9）
- 探针（未入账）：二进制可运行；`project::` 14 passed / 2 failed；`tests::below::` 14 passed / 27 failed
  - `project::file::tests::what_is_refused`：错误消息里的路径用 Windows `\` 分隔符，测试断言写死 `later/antt-project.json`（Unix `/`）
  - `project::file::tests::a_folder_with_no_real_path_is_refused`：依赖 Linux PATH_MAX（20×250 字符符号链接链 canonicalize 失败报 "too long"）；Windows `canonicalize` 用 `\\?\` 长路径可达 32767，链解析成功返回 Ok

Segment 13 (metric `below_test_failures` = `cargo test --lib -p antt-elab -- tests::below:: --test-threads=1` 的失败数，lower):
- 基线 3：`a_directory_that_may_hold_prim_lends_the_built_in_modules`（Windows 无 build id → `build_is_identified()` false → 缓存被禁用）；`archive::a_folder_of_parts_is_asked_only_for_what_it_lists`（路径中间节点是文件时 Windows 报 ERROR_PATH_NOT_FOUND→NotFound，Linux 报 NotADirectory）；`a_directory_below_that_does_not_lie_apart_from_the_cache_is_refused`（Windows `DirEntry::metadata()` 是目录枚举缓存里的日期，滞后于 symlink 创建）
- 修法：
  - `artifact.rs`：Windows `linker_build_id` 读自身 exe 的 PE CodeView 调试记录（RSDS 的 16 字节 GUID + 4 字节 age），无记录时回退到对整个 exe 字节做 SHA-256；`build_id_of`/`build_id_among`（ELF）只在非 Windows 或测试时编译
  - `session/below.rs`：`Below::bytes` 的 Windows 错误归一化——ERROR_PATH_NOT_FOUND 且路径上有已存在的非目录节点 → `NotADirectory`
  - `tests/below.rs`：`holds()` 用 `std::fs::symlink_metadata(&path)` 代替 `e.metadata()`（Windows 上 DirEntry 日期来自列举缓存）
- (keep 0) 3 → 0：`tests::below::` 41 passed, 0 failed（commit 13bfb89）
- 回归：antt-cli 测试 10/10；`artifact::json_tests::the_kernel_line_is_taken_apart_as_it_was_put_together` 通过；重建 antt.exe 后 primer 带缓存 check：冷 5.17 s→热 0.08 s（92 个缓存文件），`90 module(s), 2334 declaration(s) admitted, 0 not` exit 0

Segment 14 (metric `project_test_failures` = `cargo test --lib -p antt-elab -- project:: --test-threads=1` 的失败数，lower):
- 基线 2：`project::file::tests::what_is_refused`（期望消息里写死 `later/antt-project.json`，Windows `Path::display` 用 `\`）；`project::file::tests::a_folder_with_no_real_path_is_refused`（依赖 Linux PATH_MAX：20×250 字符链接链 canonicalize 失败；Windows 用 `\\?\` 长路径能解析）
- 修法（仅测试文件 `project/file/tests.rs`）：
  - 期望路径用 `std::path::MAIN_SEPARATOR` 构造
  - Windows 上用自指 symlink `app/loopy -> loopy`（canonicalize 失败 FilesystemLoop，错误信息为本地化中文）作为“no real path”夹具；断言按平台/键取词（src: "no real path"；mounts: Windows "cannot read its antt-project.json"，非 Windows "too long"）
  - `none/../../q` 与 `Project::locate(at/X.antt)` 两处 POSIX 解析语义断言在 Windows 上 cfg 排除（Windows canonicalize 先词法消去 `..`，不看缺失的 `none`；且长链在 Windows 可解析）
- (keep 0) 2 → 0：`project::` 16 passed, 0 failed（commit 533d2e7）

Segment 15 (metric `carried_test_failures` = `cargo test --lib -p antt-elab -- tests::carried:: --test-threads=1` 的失败数，lower):
- 基线 28（263 passed, 1 ignored）：`linked` 6 个报 "the output of a lower step changed during this check"；`record` 多项断言不符；`ties` 2；`by_need` 1
- 根因：`Lower::of` 用 `std::fs::File::open(dir/carried)` 打开步目录做 inode 持有；Windows 上 `File::open` 对目录返回 PermissionDenied（需 `FILE_FLAG_BACKUP_SEMANTICS`）→ 所有步目录 unheld → `folders_have_stayed(false)` 恒 false（interface 检查被拒），且 `steps()` 把步当作普通目录
- 修法：`session/below.rs` 加 `open_folder`（Windows 用 `OpenOptions::new().read(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(path)`，其他平台 `File::open`）
- (keep 0) 28 → 0：`tests::carried::` 291 passed, 0 failed, 1 ignored（commit 3a4efa9）
- 回归：`tests::below::` 41/41、`project::` 16/16 仍全过；checks exit 0

Segment 16 (metric `ide_test_failures` = `cargo test --lib -p antt-elab -- tests::ide:: --test-threads=1` 的失败数，lower):
- 基线 11（104 passed, 1 ignored）：10 处是 IDE 输出路径字符串按平台分隔符不同（生产代码 `Path::display()` Windows `\`，测试期望用 `dir.join("src/...")` 混合分隔符或用 `ends_with("Data/Nat/...")`）；1 处（`an_analysis_sees_a_file_come_or_go_while_it_runs`）是 Windows 符号链接目标若含 `/` 不能解析（错误 123 InvalidFilename）
- 修法：
  - `tests/mod.rs` Windows `symlink` helper：目标含 `/` 时替换为 `\` 再建链接
  - `tests/ide.rs`：期望路径用路径段 join 构造；`slashed`/`slashed_debug` 归一化比较；缓存用例对 Debug 行把 `\\` 归一为 `/`
- (keep 0) 11 → 0：`tests::ide::` 115 passed, 0 failed, 1 ignored（commit 0f7cdca）
- 回归：`project::` 16/16、`tests::below::` 41/41 仍全过；checks exit 0

Segment 17 (metric `portability_test_failures` = 五个路径/名字可移植性测试的失败数，lower):
- 基线 5：`tests::build`（caller.file 的 `ends_with("tests/build.rs")` 分隔符）、`tests::visibility`（期望路径混合分隔符）、`tests::message`（blame 路径表用 `/`）、`tests::lower`（`rsplit_once("src/")`）、`tests::modules`（含换行/回车/尾随空格的文件名在 NTFS 无法创建/被截断）
- 修法（测试文件）：路径比较按 `MAIN_SEPARATOR` 归一到 `/` 或按路径段构造；modules 的 line/icon/tail 三个用例 `cfg(not(windows))`
- (keep 0) 5 → 0：五个测试全过（commit 58847a1）；checks exit 0

Segment 18 (metric `skipped_test_failures` = `cargo test --lib -p antt-elab -- tests::skipped_for_anothers_sake:: --test-threads=1` 的失败数，lower):
- 基线 4（19 passed）：会话打开失败 "no room for the kernel's built-in definitions"；VAD/commit 探针：每会话 judge `Memory` 先按 first_room 提交 16GB heap + 4GB stack + 1GB code + 512MB×3 rows（judge 的 `Cells::new` 在 Windows 整块 commit）；retained `Checked` 多时耗尽 commit；且 roomy 槽位（2048 个）用尽后 values/judge `Words`/`Cells` 走 `map(0, 整个)` 回退，一次会话瞬增 ~60GB commit
- 修法：
  - `antt-appendvec`：Windows `CHUNK` 64 MiB → 1 MiB；新增 `Region::make_writable`（页粒度提交）；`AtomicIndex` 只提交首个 tier（128 KiB），后续 tier 在首次填充前提交，`insert` 返回 `IndexInsertError::Full/Commit`；`antt-terms` 把 Commit 转成 arena commit refusal
  - `antt-values` 与 `kernels/judge` 的 `raw.rs`：`Words`/`Cells` 的 roomy 布局失败时在 Windows 用 `reserve_span(0, 小初始, 总长)` 惰性 span 回退（写到哪提交到哪），不再整块 commit
  - `kernels/judge/src/door.rs`：Windows `first_room` 把初始 room 限制到小值（`min(most, 1<<20)` → `LEAST`），需要更多时由 `Hand::run` 的 `Limit::Memory` 重试逐级放大
- (keep 0) 4 → 0：`tests::skipped_for_anothers_sake::` 23 passed（commit a6daa8a）
- 回归：antt-appendvec 17/17、antt-values 10/10；重建 antt.exe 后 primer 带缓存 check：冷 3.98 s → 热 0.14 s，90 模块 2334 声明 admitted，exit 0
- 复测（segment 19 前）：`cargo test --lib -p antt-text -- --test-threads=1` → **162 passed, 0 failed**（之前 1 失败/并行 25 失败的 commit 预算 backlog 已消除）

Segment 19 (metric `walk_test_failures` = `cargo test --lib -p antt-elab -- tests::the_walk:: --test-threads=1` 的失败数，lower):
- 基线 3（80 passed）：`a_child_spelled_like_the_library_covers_it_whether_or_not_it_can_be_had`（`src/D/K/lib.antt` 与 `places_at` 的 `Lib.antt` 在大小写不敏感 FS 上是同一文件）；`a_path_goes_down_behind_each_of_several_rows`（`src/r.antt` 与 `src/R.antt` 冲突）；`an_editor_is_led_from_each_part_of_a_use_line_that_goes_through_a_row`（`ends_with("src/X.antt")` 分隔符）
- 修法（仅测试）：前两个加 `#[cfg(not(windows))]` + 注释；第三个路径用 `replace(MAIN_SEPARATOR, "/")`
- (keep 0) 3 → 0：`tests::the_walk::` 81 passed（commit 21b13db）；checks exit 0

探测补充（segment 19 后）：
- `tests::print::` 236 passed / 0 failed / 2 ignored（468 s）
- `tests::modules::` 479 passed / 0 failed / 1 ignored（770 s）
- 顶层单元组：`artifact::` 25/25、`elab::` 194/194（1 ignored）、`report::` 44/44、`matter::` 57/3 failed、`session::` 40/1 failed

Segment 20 (metric `matter_test_failures` = `matter::tests::the_makers_of_*` 与 `tests::matter_session::each_reason_why_a_file_is_no_module_has_its_data` 的失败数，lower):
- 基线 4：三个源码扫描测试按 `"/tests.rs"`、`"/src/tests/"` 过滤路径并与 `/` 拼接的文件名比较；Windows 路径为 `\`，过滤失效把 `matter/tests.rs` 等算进去（计数 10 vs 6、2 vs 1）。`matter_session` 测试的期望项目路径 `room.join("p/antt-project.json")` 为混合分隔符；生产输出为原生 `\`
- 修法（仅测试）：扫描结果路径用 `replace(MAIN_SEPARATOR, "/")` 归一化；`put` 按 `/` 拆段 join 构造原生路径
- (keep 0) 4 → 0：四个测试全过（commit 6b54b75）；checks exit 0

Segment 21 (metric `integration_test_errors` = `cargo test --no-run --tests -p antt-export` 与 `-p antt` 的 rustc error 数，lower):
- 基线 4：antt-export `tests/command.rs` 3 个 E0433（`std::os::unix::fs::symlink` ×2、`std::os::unix::net::UnixListener`）；antt `tests/common/consumer.rs:89` 1 个 E0433（`std::os::unix::fs::symlink` 建目录链接）
- 修法（仅测试）：antt-export `command.rs` 加跨平台 `symlink` 辅助（Windows 按目标 is_dir 选 symlink_dir/file），UnixListener socket 用例 `cfg(unix)`；antt `tests/common/mod.rs` 加 `common::symlink`（目标 `/`→`\`，相对目标按链接所在目录解析），替换 cli_axioms/cli_interface/cli_fmt_operators/cli_no_module/cli_project 的 unix symlink；`tests/common/consumer.rs` 加 `link_dir`；report.rs 的 chmod 仅 unix；cli_address_space_limit 的 sh/ulimit/信号测试 `cfg(unix)`
- (keep 0) 4 → 0：antt-export 与 antt 的 `--tests` 全部编译通过（commit c5988ba）；checks exit 0

Segment 23 (metric `export_limit_test_failures` = antt-export `command` 测试的两个 arena/线程地址空间限制用例失败数，lower):
- 基线 2：`a_full_arena_is_said_in_words`、`no_room_for_the_working_thread_is_said_in_words` 都靠 `sh -c "ulimit -v N; exec …"`；MSYS sh 接受 ulimit -v 但不施加限制，实际 exit 0 而非 3
- 修法：两个测试加 `#[cfg(unix)]` + 注释（Windows 无 RLIMIT_AS 等价物）；其余 antt-export 集成测试 10+6+2+4+3+5+4 全过
- (keep 0) 2 → 0（commit 6a2fd46）；checks exit 0
- CLI 集成测试抽样：cli_no_module 9/9、cli_fmt_operators 17/17、cli_interface 28/28；cli_axioms 12/2、cli_imports 12/2、cli_project_of_the_working_directory 7/1（路径分隔符输出/期望差异，backlog）

Segment 24 (metric `cli_sample_failures` = cli_axioms/cli_imports/cli_project_of_the_working_directory 三个测试二进制的失败数，lower):
- 基线 5：cli_axioms 2（summary_of 期望 `/` 分隔路径、refusal 期望 `./antt-project.json`）；cli_imports 2（期望 `./b/src`、`./antt-project.json`）；cli_project 1（**真实 CLI bug**：`antt info C:\...\f.antt` 被 `rsplitn(3, ':')` 把盘符冒号当 LINE:COL，报 malformed）
- 修法：`antt-cli/src/lib.rs` 的 `info()` 在没有数字 LINE:COL 后缀且 spec 以盘符 `X:` 开头时按普通 FILE 处理（按 Windows 盘符规则）；测试侧 summary_of/refusals/said 路径分隔符归一化为 `/`
- (keep 0) 5 → 0：cli_axioms 14/14、cli_imports 14/14、cli_project 8/8（commit 9f453e6）；回归 cli_flags 发现 2 失败转 segment 25

Segment 25 (metric `cli_flags_failures` = `cli_flags` 测试二进制失败数，lower):
- 基线 2：ANTT_CACHE_DIR 与缺失 FILE 参数用 Unix 绝对路径 `/nonexistent/...`，在 Windows 上是相对路径 → antt 打印 cache 目录 warning，stderr 行数/内容不符
- 修法：新增 `nonexistent(name)`（Windows `C:\nonexistent\name`，其他 `/nonexistent/name`），用于 ANTT_CACHE_DIR 与 X.antt 参数
- (keep 0) 2 → 0：cli_flags 7/7（commit 013751d）；checks exit 0

Segment 26 (metric `cli_more_failures` = cli_summary 与 cli_print_json 两个测试二进制失败数，lower):
- 基线 6：cli_summary 1（期望 `/` 路径，Windows 输出 `\`）；cli_print_json 5（JSON `file` 字段/ stderr 行使用 `\`；long-path subfolder 测试前提在 Windows 不成立；3000 个重复参数超过 Windows 32 KiB 命令行上限报 os error 206）
- 修法（仅测试）：输出/JSON `file` 字段与 stderr 查找统一 `/` 归一化；long-path 子目录测试 `cfg(not(windows))`；重复参数 Windows 降到 500 个
- (keep 0) 6 → 0：cli_summary 10/10、cli_print_json 10/10（commit 9f955dc）；checks exit 0

Segment 27 (metric `cli_info_progress_failures` = cli_info_fillings 与 cli_progress 两个测试二进制失败数，lower):
- 基线 5：cli_info_fillings 3（JSON/文本输出的定义路径用 `\`，测试期望 `/`）；cli_progress 2（测试用 Python `pty` 制造终端，Windows 无 pty）
- 修法（仅测试）：cli_info_fillings 加 `json_of`（递归归一化 JSON 字符串分隔符）与 4 处文本输出 `.replace(MAIN_SEPARATOR, "/")`；`cli_progress.rs` 整个测试目标 `#![cfg(unix)]`；另修 cli_cache_on_trust 的 `/dev/full` 块 `cfg(unix)`
- (keep 0) 5 → 0：cli_info_fillings 29/29、cli_progress 0 tests、cli_cache_on_trust 15/15（commit 33421bb）；checks exit 0
- 其他抽样全过：cli_print_surface 13、cli_nf_shared 15、cli_jobs_exceptions 5、cli_last_line 4、cli_names 3、cli_clause_reads_cached 3、cli_print_derived 2、cli_syntax_import 2、cli_texts_in_types 2、cli_module_blocks 2

Segment 28 (metric `cli_misc_failures` = cli_dir_cache/cli_native_flag/cli_report_project 各一失败测试的失败数，lower):
- 基线 3：
  - `cli_dir_cache::stale_temporaries_in_the_cache_are_swept_...`：**Windows 真实 bug**——`antt-process-sys::pid_alive` 只看 `OpenProcess` 是否成功；进程已退出但父进程仍持有其 handle 时 `OpenProcess` 成功（exit code 0），误判为存活 → sweep 不删除
  - `cli_native_flag::the_language_server_goes_by_the_project_file`：测试把含 `\` 的 Windows 路径原样塞进 JSON 字符串 URI → LSP 报 invalid escape
  - `cli_report_project::what_else_the_document_says`：默认 `process_memory_bytes` 在 Windows 为 null（`antt_meter::default_limit` 读 Linux /proc），测试断言 >0
- 修法：`pid_alive`（Windows）用 `GetExitCodeProcess(...) != STILL_ACTIVE` 判断；LSP 测试用 `serde_json::to_string` 转义 URI；`process_memory_bytes` 断言按平台区分（Windows null）
- (keep 0) 3 → 0（commit a2308cf）；全量回归 cli_dir_cache 24/24、cli_native_flag 36/36、cli_report_project 21/21；checks exit 0；另 cli_holes_cached 25/25 全过

Segment 29 (metric `cli_more2_failures` = cli_many_holes 与 cli_import_at_a_limit 失败数，lower):
- 基线 5：cli_many_holes 1（期望 `./src/M.antt`，Windows 输出 `.\src\M.antt`）；cli_import_at_a_limit 4（期望 `src/A.antt:` 行，Windows 输出 `src\A.antt:`）
- 修法（仅测试）：`cli_import_at_a_limit::check` 返回值与 `cli_many_holes` 的 whole.stderr 做 `replace(MAIN_SEPARATOR, "/")`
- (keep 0) 5 → 0：cli_many_holes 10/10、cli_import_at_a_limit 8/8（commit 5708f19）；checks exit 0；cli_how_a_path_begins 10/10 全过

Segment 30 (metric `cli_unused_use_failures` = cli_unused_use 测试二进制失败数，lower):
- 基线 2：`Dir::warnings` 只去前缀 `./`，Windows 输出 `.\App.antt` / 提示 `` `antt check .\Many.antt` ``
- 修法（仅测试）：先 `replace(MAIN_SEPARATOR, "/")`，trim `./`，并去掉反引号提示里的 `./`
- (keep 0) 2 → 0：cli_unused_use 4/4（commit 88b974a）；checks exit 0
- 其他抽样全过：cli_memory_limit 7、cli_visibility 6、cli_stands_as_judged 5、cli_with_holes 4、cli_one_library 4、cli_looping_texts 10、cli_out_of_room 6

Segment 31 (metric `cli_more3_failures` = cli_in_part/cli_like_a_constructor/cli_no_huge_pages/cli_opened_field_cache/cli_streams_that_cannot_be_written 失败数，lower):
- 基线 9：cli_in_part 1、cli_like_a_constructor 3、cli_opened_field_cache 1（输出路径分隔符）；cli_no_huge_pages 1（读 `/proc/<pid>/status`，Linux only）；cli_streams 3（`/dev/full` NoRoom ×2 与 LSP 测试 JSON URI 未转义）
- 修法（仅测试）：四处输出归一化 `/`；`cli_no_huge_pages` 整文件 `cfg(target_os = "linux")`；`cli_streams` 的 `To::NoRoom` 变体与两个 NoRoom 测试 `cfg(unix)`，LSP 测试 `serde_json::to_string` 转义 URI 且 Windows 只跑 NoReader
- (keep 0) 9 → 0：cli_in_part 8/8、cli_like_a_constructor 4/4、cli_no_huge_pages 0 tests、cli_opened_field_cache 1/1、cli_streams 2/2（commit 4ed758a）；checks exit 0
- 其他抽样全过：cli_what_antt_says_to_write 16、cli_print_records 1、cli_twin_cache 1、cli_forged_interface 2、cli_header_alone 2
- CLI 收尾抽样全过：cli_feature_edits 3、cli_a_call_breaks_off 5、cli_fmt_deep_nest 1、cli_holes_filled 4、cli_import_order 2、cli_lib_files 1、cli_project_file_edits 1、cli_seeming_paths 2、cli_whole_file_edits 1；cli_process_memory 0 tests（cfg linux）

Segment 32 (metric `one_session_failures` = one_session_oracle 报告的差异数，lower):
- 基线 2：`the value put back, without the extension, the cache` / `on threads, the cache` 报 `records\t.B.decls.oantt has other bytes`
- 根因：oracle 的 `modules_files` 过滤只匹配 `records/`（正斜杠），Windows 上 `seen::files_of` 的 key 用 `\`，于是按会话形状合法不同的 records 文件被拿去比较
- 修法（仅测试）：`modules_files` 用 `MAIN_SEPARATOR`→`/` 归一化后过滤（commit 6c2466f）
- (keep 0) 2 → 0；checks exit 0
- 其他 oracle 抽样全过：artifact_identity_oracle 1、fillings_oracle 11、library_session_oracle 1、parallel_oracle 1、schedule_oracle 7、surface_steps_oracle 1、unused_oracle 3；incremental_oracle/walks_oracle 在 300 s 超时截断（未完整跑完，无失败记录）

Segment 33 (metric `report_failures` = antt_report 失败测试数，lower):
- 基线 2：report_goldens（62 个 golden 的 `"file"` 字段期望 `/`）与 a_report_carries_an_imported_modules_diagnostics 的 `in_file` 断言（Windows 路径 `\`）
- 修法（仅测试）：`normalized()` 递归把 `file` 字符串的 `MAIN_SEPARATOR` 归一化为 `/`；`in_file` 同样归一化（commit acee10a）
- (keep 0) 2 → 0（19 passed）；checks exit 0
- 非 cli 抽样新增全过：front_page 2、primer 11、fmt_clean 1、formats_alone 1、invisible_characters 6、long_runs_are_read_whole 2、native_ops_by_number/large/law/native_text_law 各 1、calls_table 0 tests、theory_index 1、what_is_derived_is_the_kernels 1、what_no_text_can_do 1、what_the_cache_brings... 2、matches_terms 1、normal_forms_recheck 1、printed_types_read_back 2、kept_refusals 2、mentions_cover_traces 1、universe_coherence 1、record_spelling_coherence 1、hit_coe_coherence 1、conv_alias/kan/record 各 1、sealed_constants 3、solving_is_stable 0 tests

Segment 34 (metric `json_mount_failures` = formers/grind/m_types/omega/search_omega 失败数，lower):
- 基线 438：formers 1、grind 306、m_types 1、omega 107、search_omega 23
- 根因（仅测试）：五个测试用 `format!` 把 `root.join("lib").display()` 直接嵌进 `antt-project.json` 的 mounts 字符串；Windows 路径反斜杠构成非法 JSON 转义（如 `\g`、`\n`、`\R`），serde_json 拒绝项目文件，report 的 declarations 为空/缺失键
- 修法：路径用 `serde_json::to_string` 转义后再嵌入（commit a3ea3d4）
- (keep 0) 438 → 0：formers 1、grind 332、m_types 1、omega 123、search_omega 24 全过；checks exit 0
- 本批其他抽样全过：crafted_runs_are_refused_in_words 2、cured_by_the_new_matches 4、deep_recursion 2、elim_known_limit_words 5、literals_near_the_caps 1、makers_that_take_the_stack_budget 1、numeral_depth 2；fixture_gate 在 300 s 超时截断（未完整跑完）

Segment 35 (metric `project_gate_failures` = project_gate 报告的失败数，lower):
- 基线 1156：`ELSEWHERE`/`STEP_LIMITS` 用 `/` 分隔的相对目录名（如 `fixtures/`），Windows 上 `folder.strip_prefix(&root).display()` 用 `\`，匹配失败 → fixtures 等项目被当成本地项目检查
- 修法（仅测试）：`shown` 目录名用 `MAIN_SEPARATOR`→`/` 归一化（commit 437635b）
- (keep 0) 1156 → 0；checks exit 0
- 本批其他抽样全过：port_gate 1、nesting_floor_tool 0 tests、one_value_under_one_substitution 4、probes 15、small_texts 18、steps_bound_time_surface_guard 2、the_copy_prints_what_the_plain_printer_prints 16、the_stack_budget_has_no_default 1、time_follows_steps 0 tests、unifier_rules 33；另有 a_long_list_is_admitted 0 tests、a_number_is_shown_as_it_is_read 4、a_registry_larger_than_a_set 1、a_solution_does_not_go_by_the_order_of_declarations 1、a_solution_forgets_nothing 2、a_value_as_data 1、a_walk_that_cannot_hold_is_refused_at_once 1、an_annotation_that_is_no_type 1、incr_file_parts 7、incr_recorder_smoke 2、incr_reuse_precision 25、incr_rule_parts 47
- 收尾抽样全过：fixture_gate 11（125 s）、全部 cost/guard 目标 0 失败（含 a_deep_candidate、a_*_cost、chain_*、rw_*、simp_*、where_block_check_cost、wide_constructor_clause_check_cost 等约 60 个目标）；仅 incremental_oracle/walks_oracle 在 300 s 超时截断（未完整跑完）

Segment 36 (metric `written_edits_failures` = incremental_oracle 的 written-down edits 测试失败数，lower):
- 慢 oracle 复跑：walks_oracle 全过（`WALKS-ORACLE: 385 runs side by side said what one thread says`）；incremental_oracle `every_edit_of_the_fixture` 在 1800 s 仍超时（重计算，未完整跑完）；跳过它后 6 passed / 1 failed / 6 ignored
- 基线 1：`the_edits_of_the_fixture_are_written_down` 在 `strip_prefix("fixtures/surface/libraries/incr/")` 处 panic——Windows `ws.rel` 返回 `\` 分隔路径
- 修法（仅测试）：`every_edit_as_lines` 的 `file` 用 `MAIN_SEPARATOR`→`/` 归一化后再 strip_prefix/写 JSONL（commit c6a94a1）
- (keep 0) 1 → 0；checks exit 0

全量回归（未入账）：antt-elab lib 全量单线程 `6331 passed, 0 failed, 43 ignored`（3763.81 s，exit 0，日志 `.auto/full-elab.txt`）；workspace lib 除 antt-elab 全量单线程 773 passed / 0 failed / 1 ignored（exit 0，日志 `.auto/workspace-lib.txt`）；集成测试全量逐目标运行 202 个目标：200 个 0 失败、incremental_oracle 1800 s 超时（仅 `every_edit_of_the_fixture` 未完整跑完）、`report` 目标名无效（补跑 `antt_report` 19/19 通过，日志 `.auto/full-integration.txt`、`.auto/antt-report-full.txt`）。release 补跑 `incremental_oracle_every_edit_of_the_fixture`：1 passed / 0 failed（1417.02 s，日志 `.auto/release-incr-test.txt`）。至此 202 个集成目标全部通过；上游 `ignored` 的 `every_edit_of_lib` 仍跳过。

Segment 37 (metric `faults_failures` = elab faults 组失败测试数，lower):
- 重计算 elab 组抽样：faults 71 passed / 1 failed（`every_catch_of_a_panic_in_this_crate_is_known`，期望源文件名 `/` 而 Windows 扫描得 `\`）；filled 23 passed / 7 ignored；tactics 62 passed / 0 failed
- 修法（仅测试）：faults.rs 的源文件相对名按 `MAIN_SEPARATOR`→`/` 归一化（commit 74ccd5c）
- (keep 0) 1 → 0；checks exit 0
