import { BadRequestException, Body, Controller, Delete, Get, Header, HttpCode, Inject, Param, ParseUUIDPipe, Patch, Post, UseGuards } from '@nestjs/common';
import { AccountRequired, IntegrationAccess, OpenToViewers, Person, Tenant, TenantGuard, type WorkspacePerson } from './access.js';
import { InvitationTokenDto, validate, WorkspaceRoleDto } from './dto.js';
import { WorkspaceInvitations } from './workspace-invitations.js';
import { signedInPerson, WorkspaceMembers } from './workspace-members.js';

const userIdPattern = /^[A-Za-z0-9-]{16,64}$/;

function memberId(value: string) {
  if (!userIdPattern.test(value)) throw new BadRequestException('Unknown member id.');
  return value;
}

@Controller('v1')
@UseGuards(TenantGuard)
export class WorkspaceController {
  constructor(@Inject(WorkspaceMembers) private readonly members: WorkspaceMembers,
    @Inject(WorkspaceInvitations) private readonly invitations: WorkspaceInvitations) {}

  @Get('workspaces')
  @Header('Cache-Control', 'private, no-store')
  workspaces(@Person() person: WorkspacePerson | undefined) {
    return this.members.workspaces(signedInPerson(person));
  }

  @IntegrationAccess('read')
  @Get('workspace/members')
  @Header('Cache-Control', 'private, no-store')
  list(@Tenant() tenant: string) {
    return this.members.members(tenant);
  }

  @Patch('workspace/members/:userId')
  changeRole(@Person() person: WorkspacePerson | undefined, @Tenant() tenant: string, @Param('userId') userId: string,
    @Body(validate(WorkspaceRoleDto)) body: WorkspaceRoleDto) {
    return this.members.changeRole(person, tenant, memberId(userId), body.role);
  }

  @OpenToViewers(true)
  @Delete('workspace/members/:userId')
  remove(@Person() person: WorkspacePerson | undefined, @Tenant() tenant: string, @Param('userId') userId: string) {
    return this.members.remove(person, tenant, memberId(userId));
  }

  @Get('workspace/invitations')
  @Header('Cache-Control', 'private, no-store')
  listInvitations(@Person() person: WorkspacePerson | undefined, @Tenant() tenant: string) {
    return this.invitations.list(person, tenant);
  }

  @AccountRequired('invite people')
  @Post('workspace/invitations')
  @Header('Cache-Control', 'no-store')
  invite(@Person() person: WorkspacePerson | undefined, @Tenant() tenant: string, @Body(validate(WorkspaceRoleDto)) body: WorkspaceRoleDto) {
    return this.invitations.create(person, tenant, body.role);
  }

  @Delete('workspace/invitations/:invitationId')
  revoke(@Person() person: WorkspacePerson | undefined, @Tenant() tenant: string,
    @Param('invitationId', ParseUUIDPipe) invitationId: string) {
    return this.invitations.revoke(person, tenant, invitationId);
  }

  @OpenToViewers(true)
  @Post('invitations/preview')
  @HttpCode(200)
  @Header('Cache-Control', 'no-store')
  preview(@Person() person: WorkspacePerson | undefined, @Body(validate(InvitationTokenDto)) body: InvitationTokenDto) {
    return this.invitations.preview(person, body.token);
  }

  @AccountRequired('join a workspace')
  @OpenToViewers(true)
  @Post('invitations/accept')
  @HttpCode(200)
  accept(@Person() person: WorkspacePerson | undefined, @Body(validate(InvitationTokenDto)) body: InvitationTokenDto) {
    return this.invitations.accept(person, body.token);
  }
}
