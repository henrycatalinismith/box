cask "box" do
  version "2026.12.14"
  sha256 "137e4bb1a1c388ed8c6e49d217cd58f59db81694a5b9626fa88ec746ca399d3e"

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
