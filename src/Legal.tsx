import Icon from "./Icons";

export default function Legal({ onBack }: { onBack: () => void }) {
  return (
    <section className="narrow">
      <button type="button" className="back" onClick={onBack}>
        <Icon name="back" /> Settings
      </button>
      <h1>Legal</h1>
      <p>
        Chompy is an independent, unofficial project. It is not affiliated with, endorsed by or
        reviewed by Google LLC or YouTube. YouTube is a trademark of Google LLC. The project claims
        no rights to that name, to the service or to any videos.
      </p>
      <p>
        The app does not come with any videos and does not publish any. All content belongs to its
        respective rights holders. Only download videos when you have the right to do so, for
        example because the law or the rights holder allows it. You use the app at your own risk and
        are responsible for complying with applicable law and the terms of the services you use.
      </p>
      <p>
        The finished packages come with mpv, FFmpeg and QuickJS-ng, and the app downloads yt-dlp.
        These are separate programs under their own licenses, which are in the folder “licenses” of
        the app and in its source code.
      </p>
      <p>
        Chompy is free of charge and does not accept donations or payments. Its code is available
        under the GNU General Public License, version 3. Copyright (C) 2026 F14v1o.
      </p>
      <p>
        The software is provided as is, without warranty of any kind. To the extent permitted by
        law, the author is not liable for damages that arise from its use.
      </p>
    </section>
  );
}
