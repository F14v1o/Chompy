export default function Legal({ onBack }: { onBack: () => void }) {
  return (
    <main>
      <button type="button" className="link" onClick={onBack}>
        Zurück
      </button>
      <h1>Rechtliches</h1>
      <p>
        HaiRohr ist ein unabhängiges, inoffizielles Projekt. Es ist nicht mit Google LLC oder YouTube
        verbunden und wird von ihnen weder unterstützt noch geprüft. YouTube ist eine Marke von Google
        LLC.
      </p>
      <p>
        Die App speichert und verbreitet selbst keine Videos. Alle Inhalte gehören ihren jeweiligen
        Rechteinhabern. Nutzer sind selbst dafür verantwortlich, geltendes Recht und die Bedingungen
        der Dienste einzuhalten.
      </p>
      <p>Die Software wird ohne Gewähr bereitgestellt.</p>
    </main>
  );
}
