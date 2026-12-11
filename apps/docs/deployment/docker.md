# Docker

Every target writes a `Dockerfile` into its output directory: a multi-stage
build that ends in a small image running the application as an unprivileged
user.

```sh
codabra build --target api              # docker build, tagged <app>-api:latest
docker run --rm -p 8080:8080 -v api-data:/data my-app-api:latest
```

## The image

| Setting         | Value                                                     |
| --------------- | --------------------------------------------------------- |
| `PORT`          | The target's port; the server listens on it               |
| `DATABASE_PATH` | `/data/app.db`: keep `/data` on a volume to keep the data |
| User            | Unprivileged, owner of `/data`                            |

The database schema follows the specification at each start (see
[Changing models](/format/reference#changing-models)), so deploying a new
version is building and starting the new image on the same volume.

The base images are the versions the target pack pins (see
[Available targets](/format/generate#available-targets)), which
`codabra upgrade` moves to the latest releases.

## Several targets

Each target is its own image. A Compose file that runs two of them side by side:

```yaml
services:
  api:
    build: apps/api
    ports: ['8080:8080']
    volumes: ['api-data:/data']
  web:
    build: apps/web
    ports: ['3000:3000']
    volumes: ['web-data:/data']
volumes:
  api-data:
  web-data:
```

## Codabra in Docker

Codabra itself has an image, `ghcr.io/ndnci/codabra`, that holds only its static
binary: generate in CI without installing anything.

```sh
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/work" ghcr.io/ndnci/codabra generate
```

Tags: `X.Y.Z` for each release, `X.Y` and `latest` for releases without a
suffix, and `edge` for the `main` branch.
