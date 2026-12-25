class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.5.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.5.0/nifrs-v0.5.0-aarch64-apple-darwin.tar.gz"
      sha256 "21f1f6d2803f5670e729a9333e143e8c077a2e2ecb6e49393099c9b1ffd0f325"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.5.0/nifrs-v0.5.0-x86_64-apple-darwin.tar.gz"
      sha256 "54bec9257f15f21a3778d0b08bbfea32200ff72bd272272c899895b6b37a3df9"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.5.0/nifrs-v0.5.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "a005b8b172695cd8eeba7a230dddaed844bbd545b866fbf09ee4c3c8bad99148"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.5.0/nifrs-v0.5.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "a45ddfed5ca68e14b154312c72b89b7874dfadd3a2b145db9d7bac7741c3dc95"
    end
  end

  def install
    bin.install "nifrs"
    doc.install "README.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/nifrs --version")
  end
end
