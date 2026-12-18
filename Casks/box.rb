cask "box" do
  version "2026.12.18"
  sha256 "3a5ae6de4bd72112cbf4bfeddbb79e87ed860c4dee73dee4a7c071a138bcc6df"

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
