cask "box" do
  version "2026.12.13"
  sha256 "e792b29a35cb6d51045eb9e404594e825ac0cfb74a080ff88d33afec84c4e81f"

  url "https://github.com/henrycatalinismith/box/releases/download/v#{version}/Box.zip"
  name "Box"
  desc "Native macOS client for Zellij"
  homepage "https://github.com/henrycatalinismith/box"

  depends_on arch: :arm64
  depends_on macos: ">= :ventura"
  depends_on formula: "zellij"

  app "Box.app"

  zap trash: "~/Library/Application Support/box"
end
