# Markdown 和 JSON 工具

这组命令处理 Markdown 标题, `meta` fenced block 和 JSON 路径. 各命令参数和外部依赖见 [命令总览](bin-programs.md#json-和-markdown).

## md2table

`md2table` 将 Markdown 标题和 `meta` 整理成表格. 每个以 `#` 开头的标题对应一行, 不限制标题级别. 首个标题之前的内容作为文件级数据项, 标题使用文件名; 没有标题的文件也至少生成文件级数据项. `md2table` 不要求 `meta` 存在 `match`, `get` 或 `to`.

```bash
md2table input.md -o output.csv --to-db data.db:episode
```

输出文件使用 Tab 分隔并带 UTF-8 BOM. SQLite 导入会删除并重建目标表, 列类型均为 `TEXT`.

## json_get

`json_get` 按 `<JSON 文件路径>:<JSON 路径>` 读取数据. 使用最后一个冒号分割文件路径和 JSON 路径; 不提供参数时从标准输入读取表达式.

```bash
json_get '/data/583729.json:subject/date'
json_get '/data/583729.json:subject/{date name}'
json_get '/data/583729.json:episodes/airdate'
json_get '/data/583729.json:episodes[duration=1500]/{name airdate}'
json_get '/data/583729.json:episodes[0]/name'
json_get '/data/583729.json:{subject/date episodes[duration=1500]/{name airdate}}'
```

`{...}` 选择多个字段或嵌套路径. 数组路径可使用数字下标或 `[key=value]` 筛选; 不指定筛选时按数组元素提取. 具体路径处理由 `src/json_path.rs` 实现.

## md_update

`md_update` 根据标题区域或文件级区域内的 `meta` 读取 JSON, 创建或覆盖 `to` 指定的 fenced block, 原地修改输入 Markdown.

````markdown
```meta
match: /data/583729.json:episodes[id=1687829]
to: json out
```
````

`match` 使用与 `json_get` 相同的 JSON 路径, 支持字段集合. 上例更新同一区域内的 `json out` fenced block; 不存在时创建.

## 实现

`src/markdown.rs` 处理标题, meta 和 fenced block, `src/json_path.rs` 处理 JSON 路径, `src/sqlite.rs` 处理 SQLite 表. JSON 和 Markdown 字段保留输入顺序.
