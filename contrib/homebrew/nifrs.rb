class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.20.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.20.0/nifrs-v0.20.0-aarch64-apple-darwin.tar.gz"
      sha256 "3889059b974452a3e1b552d5480e3537b099ff1fdafcef8e99b22b2d37ba2009"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.20.0/nifrs-v0.20.0-x86_64-apple-darwin.tar.gz"
      sha256 "0f347fbf897fd6dadbce2f31b19db3d841e4960de71ae5194972793b13348e05"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.20.0/nifrs-v0.20.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "1ca7e9288632cfe6dc927a17f310d73c2bdf80495e912076ec7f6616d52c8b26"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.20.0/nifrs-v0.20.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "34ff164c68d22682d373fd05997ccbbb12dc527263bca707e72b757cea5e1750"
    end
  end

  def install
    bin.install "nifrs"
    doc.install "README.md", "DM-SANS-OFL.txt"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/nifrs --version")
  end
end
