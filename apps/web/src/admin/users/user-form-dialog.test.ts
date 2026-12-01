import { describe, expect, it } from "@rstest/core";
import type {
	CurrentUser,
	OfficialSummary,
	RoleDetail,
	UserSummary,
} from "@/api/generated/model";
import {
	assignableRoles,
	buildUpdateBody,
	linkableOfficials,
} from "./user-form-dialog";

const ROLES: RoleDetail[] = [
	{
		id: "admin",
		name: "Administrator",
		is_administrator: true,
		permissions: ["user.manage", "content.write"],
		user_count: 1,
	},
	{
		id: "writer",
		name: "Kontributor Web",
		is_administrator: false,
		permissions: ["content.write"],
		user_count: 0,
	},
	{
		id: "manager",
		name: "Pengelola Pengguna",
		is_administrator: false,
		permissions: ["user.manage"],
		user_count: 0,
	},
];

function user(role: RoleDetail): CurrentUser {
	return {
		id: "me",
		username: "me",
		display_name: "Me",
		role: {
			id: role.id,
			name: role.name,
			is_administrator: role.is_administrator,
		},
		permissions: role.permissions,
	};
}

describe("assignableRoles", () => {
	it("offers every Role to an Administrator", () => {
		expect(assignableRoles(ROLES, user(ROLES[0] as RoleDetail))).toHaveLength(
			3,
		);
	});

	it("leaves out the Administrator Role and Roles with Permissions the user lacks", () => {
		const names = assignableRoles(ROLES, user(ROLES[2] as RoleDetail)).map(
			(r) => r.name,
		);
		expect(names).toEqual(["Pengelola Pengguna"]);
	});
});

const EDITED: UserSummary = {
	id: "u1",
	username: "neng",
	display_name: "Neng Sari",
	role: { id: "writer", name: "Kontributor Web", is_administrator: false },
	is_active: true,
	has_password: true,
	passkey_count: 0,
	created_at: "2026-01-01T00:00:00Z",
	official: { id: "o1", name: "Siti Aminah", positions: ["Kasi Pemerintahan"] },
};

describe("buildUpdateBody", () => {
	const same = {
		displayName: " Neng Sari ",
		roleId: "writer",
		officialId: "o1",
		isSelf: false,
	};

	it("omits official_id and role_id when unchanged", () => {
		expect(buildUpdateBody(EDITED, same)).toEqual({
			display_name: "Neng Sari",
		});
	});

	it("sends null when the link is cleared", () => {
		expect(buildUpdateBody(EDITED, { ...same, officialId: null })).toEqual({
			display_name: "Neng Sari",
			official_id: null,
		});
	});

	it("sends the new id when another Official is chosen", () => {
		expect(buildUpdateBody(EDITED, { ...same, officialId: "o2" })).toEqual({
			display_name: "Neng Sari",
			official_id: "o2",
		});
	});

	it("omits official_id for a User with no link who still has none", () => {
		const unlinked = { ...EDITED, official: null };
		expect(buildUpdateBody(unlinked, { ...same, officialId: null })).toEqual({
			display_name: "Neng Sari",
		});
	});

	it("leaves the Role out for yourself", () => {
		expect(
			buildUpdateBody(EDITED, { ...same, roleId: "admin", isSelf: true }),
		).toEqual({ display_name: "Neng Sari" });
	});
});

describe("linkableOfficials", () => {
	const official = (
		id: string,
		is_active: boolean,
		user: OfficialSummary["user"] = null,
	): OfficialSummary => ({
		id,
		name: id,
		nipd: null,
		photo: null,
		is_active,
		positions: [],
		user,
	});
	const taken = { id: "u9", username: "x", display_name: "X" };

	it("offers active free Officials and the one the User already is", () => {
		const list = [
			official("free", true),
			official("inactive", false),
			official("taken", true, taken),
			official("o1", false, { ...taken, id: "u1" }),
		];
		expect(linkableOfficials(list, EDITED).map((o) => o.id)).toEqual([
			"free",
			"o1",
		]);
		expect(linkableOfficials(list, null).map((o) => o.id)).toEqual(["free"]);
	});
});
