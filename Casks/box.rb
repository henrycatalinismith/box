cask "box" do
  version "2026.12.12"
  sha256 "a192bd607d2636168845e0e3f9057c7d5fcb03a048d05e15be350c5c1f35ce67"

  url "https://github.com/henrycatalinismith/box/releases/download/v#{version}/Box-#{version}.zip"
  name "Box"
  desc "Native macOS client for Zellij"
  homepage "https://github.com/henrycatalinismith/box"

  depends_on arch: :arm64
  depends_on macos: ">= :ventura"
  depends_on formula: "zellij"

  app "Box.app"

  zap trash: "~/Library/Application Support/box"
end
