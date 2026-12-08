#!/usr/bin/env sh
set -eu

REPO="${TERMINALMARKDOWN_REPO:-OWNER/REPO}"
BIN_NAME="${TERMINALMARKDOWN_BIN:-terminal-markdown}"
INSTALL_DIR="${TERMINALMARKDOWN_INSTALL_DIR:-$HOME/.local/bin}"

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
    Linux)
        case "$ARCH" in
            x86_64|amd64)
                ASSET="TerminalMarkdown-linux-amd64.tar.gz"
                ;;
            *)
                echo "暂不支持的 Linux 架构: $ARCH" >&2
                exit 1
                ;;
        esac
        ;;
    Darwin)
        case "$ARCH" in
            arm64|aarch64)
                ASSET="TerminalMarkdown-macos-arm64.tar.gz"
                ;;
            x86_64)
                ASSET="TerminalMarkdown-macos-amd64.tar.gz"
                ;;
            *)
                echo "暂不支持的 macOS 架构: $ARCH" >&2
                exit 1
                ;;
        esac
        ;;
    *)
        echo "暂不支持的系统: $OS，Windows 请使用 install.ps1" >&2
        exit 1
        ;;
esac

if ! command -v curl >/dev/null 2>&1; then
    echo "需要 curl，请先安装 curl。" >&2
    exit 1
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

BASE_URL="https://github.com/$REPO/releases/latest/download"

echo "下载 $ASSET ..."
curl -fsSL "$BASE_URL/$ASSET" -o "$TMP_DIR/$ASSET"
curl -fsSL "$BASE_URL/$ASSET.sha256" -o "$TMP_DIR/$ASSET.sha256"

echo "校验文件..."
if command -v sha256sum >/dev/null 2>&1; then
    (cd "$TMP_DIR" && sha256sum -c "$ASSET.sha256")
elif command -v shasum >/dev/null 2>&1; then
    (cd "$TMP_DIR" && shasum -a 256 -c "$ASSET.sha256")
else
    echo "需要 sha256sum 或 shasum 来校验下载文件。" >&2
    exit 1
fi

tar -xzf "$TMP_DIR/$ASSET" -C "$TMP_DIR" TerminalMarkdown
mkdir -p "$INSTALL_DIR"
install -m 755 "$TMP_DIR/TerminalMarkdown" "$INSTALL_DIR/$BIN_NAME"

echo "已安装到: $INSTALL_DIR/$BIN_NAME"

case ":$PATH:" in
    *":$INSTALL_DIR:"*)
        ;;
    *)
        echo "请把下面这行加到你的 shell 配置文件中："
        echo "  export PATH=\"$INSTALL_DIR:\$PATH\""
        ;;
esac
