#!/bin/sh
# Publishes the pages on likeclockwork.org: LikeClockwork's home page (site/likeclockwork/), set as
# the site's front page, its Products page at /products/, and Handoff's product page at /handoff/ with the docs under it
# (/handoff/getting-started/, /handoff/guide/, ...), built by site/build.py from site/handoff/ and
# docs/. The site is WordPress in Docker on the media server (`ssh media`, container
# wordpress-wordpress-1, with WP-CLI as `wp`). The page's styles, script and pictures go to
# /wp-content/uploads/handoff/ (the home page's to /wp-content/uploads/likeclockwork/); the pages use Elementor's Canvas template, as the home page does,
# so they draw their own bar and footer. docs/website.md.
#
#   scripts/deploy-site.sh
set -eu
cd "$(dirname "$0")/.."
host=${HANDOFF_SITE_HOST:-media}
container=wordpress-wordpress-1

venv=target/site-venv
"$venv/bin/python" -c "import markdown_it, mdit_py_plugins" 2>/dev/null ||
  { python3 -m venv "$venv" && "$venv/bin/pip" install -q markdown-it-py==3.0.0 mdit-py-plugins==0.4.2; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
"$venv/bin/python" site/build.py wp "$tmp/wp" >/dev/null
mkdir "$tmp/assets"
cp site/handoff/handoff.css site/handoff/handoff.js "$tmp/assets/"
cp -R site/handoff/img "$tmp/assets/img"
mkdir "$tmp/home-assets"
cp site/likeclockwork/home.css site/likeclockwork/home.js site/likeclockwork/net.js "$tmp/home-assets/"
cp -R site/likeclockwork/img "$tmp/home-assets/img"
COPYFILE_DISABLE=1 tar --no-xattrs -C "$tmp" -czf "$tmp/site.tgz" wp assets home-assets

scp -q "$tmp/site.tgz" "$host:/tmp/handoff-site.tgz"
ssh -o BatchMode=yes "$host" sh -s "$container" <<'REMOTE'
set -eu
c=$1
wp() { docker exec -u www-data "$c" wp "$@"; }
docker cp /tmp/handoff-site.tgz "$c:/tmp/handoff-site.tgz"
rm -f /tmp/handoff-site.tgz
docker exec -u 0 "$c" sh -c '
  set -e
  rm -rf /tmp/handoff-site && mkdir /tmp/handoff-site && tar -C /tmp/handoff-site -xzf /tmp/handoff-site.tgz
  put() {
    d=/var/www/html/wp-content/uploads/$2
    rm -rf $d.new && mkdir -p $d.new && cp -R /tmp/handoff-site/$1/. $d.new/
    rm -rf $d.old && { [ ! -d $d ] || mv $d $d.old; } && mv $d.new $d && rm -rf $d.old
    chown -R www-data:www-data $d
    find $d -type f -exec chmod 644 {} + && find $d -type d -exec chmod 755 {} +
  }
  put assets handoff
  put home-assets likeclockwork
  chown -R www-data:www-data /tmp/handoff-site'

# One page: create or update by slug under a parent, as an administrator (user 1) so WordPress
# keeps the styles and script, on the Canvas template.
publish() {
  slug=$1 parent=$2 title=$3 file=$4
  id=$(wp post list --post_type=page --name="$slug" --post_parent="$parent" --field=ID)
  if [ -n "$id" ]; then
    wp post update "$id" "$file" --user=1 --post_title="$title" >/dev/null
  else
    id=$(wp post create "$file" --user=1 --post_type=page --post_status=publish \
      --post_title="$title" --post_name="$slug" --post_parent="$parent" --porcelain)
  fi
  wp post meta update "$id" _wp_page_template elementor_canvas >/dev/null
  echo "$id"
}
front=$(publish home 0 "LikeClockwork" /tmp/handoff-site/wp/home.html)
wp option update show_on_front page >/dev/null
wp option update page_on_front "$front" >/dev/null
echo "https://likeclockwork.org/ ($front)"
products=$(publish products 0 "Products" /tmp/handoff-site/wp/products.html)
echo "https://likeclockwork.org/products/ ($products)"
home=$(publish handoff 0 "Handoff" /tmp/handoff-site/wp/page.html)
echo "https://likeclockwork.org/handoff/ ($home)"
while IFS="$(printf '\t')" read -r slug title; do
  [ -n "$slug" ] || continue
  id=$(publish "$slug" "$home" "$title" "/tmp/handoff-site/wp/docs/$slug.html")
  echo "https://likeclockwork.org/handoff/$slug/ ($id)"
done <<EOF
$(docker exec "$c" cat /tmp/handoff-site/wp/docs/titles.tsv)
EOF
docker exec -u 0 "$c" rm -rf /tmp/handoff-site /tmp/handoff-site.tgz
wp fastest-cache clear all and minified >/dev/null 2>&1 || echo "warning: could not clear WP Fastest Cache"
REMOTE
