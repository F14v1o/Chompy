import { useState } from "react";
import type { Profile } from "./api";
import Icon from "./Icons";
import { MAX_NAME } from "./settings";

const SIZE = 128;

/**
 * Draws the middle of a picture into a small new one. Only its pixels remain,
 * without the place or camera details that photos often contain.
 */
async function shrink(file: File): Promise<string> {
  const bitmap = await createImageBitmap(file).catch(() => {
    throw "This picture cannot be read. Try a JPEG or PNG file.";
  });
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = SIZE;
  const context = canvas.getContext("2d")!;
  context.fillStyle = "#fff";
  context.fillRect(0, 0, SIZE, SIZE);
  context.imageSmoothingQuality = "high";
  const side = Math.min(bitmap.width, bitmap.height);
  const [x, y] = [(bitmap.width - side) / 2, (bitmap.height - side) / 2];
  context.drawImage(bitmap, x, y, side, side, 0, 0, SIZE, SIZE);
  bitmap.close();
  return canvas.toDataURL("image/jpeg", 0.85);
}

type Props = { profile: Profile; onChange: (profile: Profile) => void };

export default function ProfilePage({ profile, onChange }: Props) {
  const [error, setError] = useState<string | null>(null);
  return (
    <section className="narrow settings">
      <h1>Profile</h1>
      <div className="card">
        <div className="profile">
          <label className="picture" title="Choose a picture">
            <ProfilePicture profile={profile} />
            <input
              type="file"
              accept="image/*"
              aria-label="Choose a picture"
              onChange={async (event) => {
                const input = event.currentTarget;
                const file = input.files?.[0];
                if (!file) return;
                setError(null);
                try {
                  onChange({ ...profile, picture: await shrink(file) });
                } catch (error) {
                  setError(String(error));
                }
                input.value = "";
              }}
            />
          </label>
          <div>
            <label htmlFor="name">Name</label>
            <input
              id="name"
              type="text"
              placeholder="How others see you"
              maxLength={MAX_NAME}
              value={profile.name}
              onChange={(event) => onChange({ ...profile, name: event.target.value })}
              autoComplete="off"
              spellCheck={false}
            />
          </div>
        </div>
        {profile.picture && (
          <button
            type="button"
            className="quiet"
            onClick={() => onChange({ ...profile, picture: null })}
          >
            Remove picture
          </button>
        )}
        {error && <p className="error">{error}</p>}
        <p className="muted">
          This is not an account. Name and picture stay on this computer, and only the people you
          watch together with get to see them.
        </p>
      </div>
    </section>
  );
}

export function ProfilePicture({ profile }: { profile: Profile }) {
  const letter = [...profile.name.trim()][0]?.toUpperCase();
  return (
    <span className="avatar" aria-hidden="true">
      {profile.picture ? <img src={profile.picture} alt="" /> : (letter ?? <Icon name="person" />)}
    </span>
  );
}
