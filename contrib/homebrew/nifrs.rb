class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.19.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.19.0/nifrs-v0.19.0-aarch64-apple-darwin.tar.gz"
      sha256 "de179f31818c89598c414188440575284472a91aa290f6431e9249a2bae3130d"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.19.0/nifrs-v0.19.0-x86_64-apple-darwin.tar.gz"
      sha256 "a5ab9ee211281cfadae2d9aa1f7bb2e970aed4a7ca06f5c433d69f995266968d"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.19.0/nifrs-v0.19.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "f0de564e401be043a3236e6eaf140b4a89892e71b8a68bda20f34eb18abe3ee7"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.19.0/nifrs-v0.19.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "ba4143ad5ca9377a6bf0830224c86e13bf33ad54bde8920e189b8e100f3a4dbf"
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
