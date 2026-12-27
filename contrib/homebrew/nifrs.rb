class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.10.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.10.0/nifrs-v0.10.0-aarch64-apple-darwin.tar.gz"
      sha256 "10831238c299da216128156dcb735d15afbdbb0802b83d2c87dea17a2dbf8d73"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.10.0/nifrs-v0.10.0-x86_64-apple-darwin.tar.gz"
      sha256 "1f80006fc1f9a0908110dfa11ec7527b659b427b7a17d19541bfae28795b892a"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.10.0/nifrs-v0.10.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "3d668adc9160f2ff1f472638a877d6eeeb8ca068607e0c618ffe3854839a746c"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.10.0/nifrs-v0.10.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "7026957b5e38b8791c12ebf77d704199a29a940170937d6d09339cd9b19d3858"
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
