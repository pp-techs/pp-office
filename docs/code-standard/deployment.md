# Deployment

```sh
cp deploy/.env.example deploy/.env   # fill in the two secrets
docker compose -f deploy/compose.yml --env-file deploy/.env up -d --build
```

The server listens on `127.0.0.1:8787`. Put a TLS reverse proxy in front that passes `Host` and WebSocket upgrades through, and keep `?token=` out of its logs.

## Released images

Pushing a tag `vX.Y.Z` runs `.github/workflows/release.yml`, which publishes `ghcr.io/pp-techs/pp-office` as `X.Y.Z`, `X.Y` and `latest` (linux/amd64).

```sh
git tag v0.1.0 && git push origin v0.1.0
```

The package is private: on the host, `docker login ghcr.io` with a token that has `read:packages`, set `PP_OFFICE_IMAGE=ghcr.io/pp-techs/pp-office:0.1.0` in `deploy/.env`, then

```sh
c="docker compose -f deploy/compose.yml --env-file deploy/.env"
$c pull && $c up -d --no-build
```

## Backups

The `backup` service writes a copy of the database to the `backups` volume at start and then daily, and keeps 14 days (`PP_OFFICE_BACKUP_EVERY` seconds, `PP_OFFICE_BACKUP_DAYS`). The volume is on the same machine: copy it elsewhere too.

One copy now: `docker compose -f deploy/compose.yml --env-file deploy/.env exec backup pp-office-backup once`.

## Restore

```sh
c="docker compose -f deploy/compose.yml --env-file deploy/.env"
$c stop pp-office backup
$c run --rm --no-deps backup sh -c 'ls /backups'
$c run --rm --no-deps backup sh -c 'rm -f /data/pp-office.db-wal /data/pp-office.db-shm && cp /backups/<file> /data/pp-office.db'
$c up -d
```
