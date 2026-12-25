# shellcheck shell=bash
# How the infra tests hand images to a test server. Sourced by run.sh and vm.sh,
# which set `version` to the version of apps/api/Cargo.toml and make `tagged` an
# array.

# tag_local_images <tag>: the units ask for pranata-{api,web}:<version>, so this
# gives the local builds that tag too. An image that has it already stays as it
# is. What it tagged goes to `tagged`, for the caller to untag at the end.
tag_local_images() {
    local app ref
    for app in api web; do
        ref="localhost/pranata-$app:${version:?}"
        if ! podman image exists "$ref"; then
            podman tag "localhost/pranata-$app:$1" "$ref"
            tagged+=("$ref")
        fi
    done
}

# save_images <archive> <version or image...>: all of them in one archive, for
# pranata_images_archive. A version stands for the api and web images with that
# tag; an image is named in full, so it has a slash.
save_images() {
    local archive="$1" item refs=()
    for item in "${@:2}"; do
        case "$item" in
            */*) refs+=("$item") ;;
            *) refs+=("localhost/pranata-api:$item" "localhost/pranata-web:$item") ;;
        esac
    done
    rm -f "$archive"
    podman save --quiet --multi-image-archive -o "$archive" "${refs[@]}"
}
