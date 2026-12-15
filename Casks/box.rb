cask "box" do
  version "2026.12.15"
  sha256 "4a04f238a47beb2bef9a78c2e4f7b0697b763fb4af453f2fa1c81f7b2e583e22"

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
