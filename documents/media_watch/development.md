# Development and deployment

## Environment

Copy `examples/.env.example` to the repository-root `.env` and
`examples/compose.yml` to `compose.yml`. See the
[environment reference](../environment.md) for all variables, formats, defaults
and loading rules. Compose passes service values into the containers; the
service processes do not parse the root `.env` themselves.

## Storage and startup

Edit root `compose.yml` to bind each existing directory in `FOLDER_IDS` read-only at `/media/<folder_id>`. Update the mounts whenever the mapping changes; the service does not check whether they correspond. The example disables automatic creation of missing source directories. HLS caches live in Docker named volume `anime-server-cache:/cache`; there are no `/config` or `/data` mounts and no `config.json`.

The service listens on `0.0.0.0:8080`. Compose maps `${MEDIA_WATCH_PORT}:8080`. Verify the deployment with:

```sh
docker compose config --quiet
docker compose up -d --build
docker compose ps
curl http://127.0.0.1:${MEDIA_WATCH_PORT}/health
curl http://127.0.0.1:${VIEW_WATCH_PORT:-56082}/health
```

The bundled [tools](../tools/README.md) must populate the configured folder and media index before the browser list can return files. It also owns episode matching and danmaku ingestion. Anime Server startup performs only read-only schema validation.

From the repository root, configure the shared PostgreSQL variables and set `FOLDER_IDS` to a JSON mapping of IDs to host directories, then run `cargo run --bin path -- <folder_id>` followed by `cargo run --bin media -- <folder_id>` for each folder. These commands write to PostgreSQL, and `path` deletes stale paths in the selected folder; confirm the target database and ID before running them. Tool commands read `.env` from the current working directory. See the [tool command reference](../tools/docs/bin-programs.md) for authentication and other commands.

Recreating the container preserves the named volume. `docker compose down -v` removes named volumes and therefore deletes all HLS caches.

Use `docker compose logs -f`, `docker compose up -d --build`,
or `docker compose down` for logs, rebuilding, or stopping. After changing
the mapping and mounts, run `docker compose up -d --force-recreate`.
An alternative environment file can be specified with `docker compose --env-file /path/to/file up -d`.

## Local checks

Run backend tests from the repository root:

```sh
cargo test
cargo build
```

Run frontend checks from the service frontend directory:

```sh
cd servers/media_watch/frontend
npm test
npm run build
```

The backend tests use generated local media for media-processing and cache behavior. PostgreSQL integration checks must use a disposable PostgreSQL instance or isolated test database. Never run write tests against the production database.

Build the container image with:

```sh
docker compose build
```

Inspect the effective mounts with `docker compose config`; its output includes credentials, so do not share it. Media watch needs one read-only bind mount per ID and one `/cache` named volume. View watch publishes only its Nginx port; PostgREST is internal to the Compose network.

## Runtime credentials and privacy

Review the permissions needed by the shared PostgreSQL account and the PostgREST anonymous role in the [environment reference](../environment.md). Keep `.env` out of version control and use a deployment secret manager for production passwords.
