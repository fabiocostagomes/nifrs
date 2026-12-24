class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.4.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.0/nifrs-v0.4.0-aarch64-apple-darwin.tar.gz"
      # Substituir pelo hash em SHA256SUMS.txt após publicação da tag v0.4.0
      sha256 :no_check
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.0/nifrs-v0.4.0-x86_64-apple-darwin.tar.gz"
      sha256 :no_check
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.0/nifrs-v0.4.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 :no_check
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.0/nifrs-v0.4.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 :no_check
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
