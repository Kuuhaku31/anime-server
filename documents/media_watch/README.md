# media_watch

`media_watch` 是 PostgreSQL 驱动的浏览器媒体播放器. 它扫描已挂载目录,
为媒体建立路径和哈希索引, 使用 FFmpeg 生成 HLS 缓存, 并显示与剧集关联的弹幕.

服务通过 `MEDIA_DIR` 将一个宿主机目录只读挂载到容器 `/media`,
并用 `MEDIA_FOLDER_ID` 将该挂载对应到数据库目录标识.
PostgreSQL 保存媒体索引, 播放位置, 流选择, 剧集关联和弹幕.

## 主要功能

- 扫描媒体目录, 同步逻辑路径和内容哈希.
- 选择视频, 音频和字幕流, 按需创建和播放 HLS 缓存.
- 手动设置或在线识别当前文件的 Dandanplay 剧集 ID.
- 从数据库读取弹幕, 或在线获取并写入数据库.
- 刷新单集对应的番剧和剧集元数据.

服务不会创建数据库结构. 上线前需准备符合当前契约的 PostgreSQL 表,
并为运行账号授予所需权限.

## 部署和配置

联合部署入口为仓库根目录 `docker-compose.yml`.
宿主机目录, 端口和数据库连接通过根目录 `.env` 配置.
启动步骤及安全要求见[服务部署指南](../service-deployment.md),
变量完整列表见[环境变量参考](../environment.md).

## 详细说明

- [架构与数据流](architecture.md)
- [HTTP API](api.md)
- [数据库读写契约](database.md)
- [网页操作](ui.md)
- [本地开发与测试](development.md)
