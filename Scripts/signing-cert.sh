#!/bin/zsh
# Make a signing certificate on this Mac for WinterIsComing, once. bundle.sh signs with it when it
# is there. With one fixed signature macOS sees every rebuild as the same app, so the Accessibility
# permission stays; with the ad hoc signature each rebuild is a new app and the permission is lost.
# The certificate is self-made and lives only in your login keychain. The first time bundle.sh
# signs with it, macOS asks for your login password: choose Always Allow.
set -e
NAME="WinterIsComing Local Signing"
if security find-identity -p codesigning 2>/dev/null | grep -q "\"$NAME\""; then
    echo "Already there: $NAME"
    exit 0
fi
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
cat > "$TMP/cert.conf" <<EOF
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = $NAME
[ext]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
EOF
/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -config "$TMP/cert.conf" \
    -keyout "$TMP/key.pem" -out "$TMP/cert.pem" 2>/dev/null
KEYCHAIN=$(security default-keychain | tr -d ' "')
security import "$TMP/key.pem" -k "$KEYCHAIN" -T /usr/bin/codesign >/dev/null
security import "$TMP/cert.pem" -k "$KEYCHAIN" >/dev/null
echo "Made: $NAME"
