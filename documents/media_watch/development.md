# Development and tests

Build and deployment instructions for both services are in the
[service deployment guide](../service-deployment.md).

## Local checks

Run backend tests from the repository root:

```sh
cargo test
```

Run frontend checks from the service frontend directory:

```sh
cd servers/media_watch/frontend
npm test
```

The backend tests use generated local media for media-processing and cache behavior. PostgreSQL integration checks must use a disposable PostgreSQL instance or isolated test database. Never run write tests against the production database.
