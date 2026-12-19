cask "box" do
  version "2026.12.19"
  sha256 "6caf97d968d42b5c333fe9215633d1dd1443c5a8396a957802bfc485e4b3fe9f"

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
