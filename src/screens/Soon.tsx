export default function Soon({ title, release, text }: { title: string; release: string; text: string }) {
  return (
    <div className="wrap">
      <p className="pill red">Arrives in {release}</p>
      <h1 style={{ marginTop: 10 }}>{title}</h1>
      <p className="lede">{text}</p>
      <p className="note">You can see how it will look in the Maatalu mockup. 0.1 is dictation.</p>
    </div>
  );
}
