class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.14.1"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.14.1/nifrs-v0.14.1-aarch64-apple-darwin.tar.gz"
      sha256 "21f2ad69115c4edd8256e90c83e59fa158e15330aeae971e3c099baa5510c3bd"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.14.1/nifrs-v0.14.1-x86_64-apple-darwin.tar.gz"
      sha256 "779c54cc9efe39dc661da76e1f059bf7da9a14b9ed12343d87f4d4b05d2fcab0"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.14.1/nifrs-v0.14.1-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "ff8c0fbde18d609e00139fa68be46d432f84e5e605a6e6bf5c3400f5ff111f43"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.14.1/nifrs-v0.14.1-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "9a33ac17bf045dd2cd612865ce1ab0ac170ce8e37f12bcb8c5e23d0dac634993"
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
