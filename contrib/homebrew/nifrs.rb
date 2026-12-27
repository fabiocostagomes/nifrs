class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.13.1"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.13.1/nifrs-v0.13.1-aarch64-apple-darwin.tar.gz"
      sha256 "07d4e49bc3d8143dcaf67ca8119055b3cb05aa3f3228ecc7ed912747d24e77cd"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.13.1/nifrs-v0.13.1-x86_64-apple-darwin.tar.gz"
      sha256 "03f209dd2665faca5dfd0c7e39dea09d9a69300cd16aabe373de4a40e7da6464"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.13.1/nifrs-v0.13.1-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "7352f03ef33a62c7cc683ce48bfe456687e504c62c60855876c62ef57208e96d"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.13.1/nifrs-v0.13.1-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "d4372d472a0f02e657729f09235bda224ab8f9656359dc9357292ccd4249328d"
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
